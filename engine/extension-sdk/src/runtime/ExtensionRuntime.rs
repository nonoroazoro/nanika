use std::io::{BufReader, Read, Write, stdin, stdout};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::RecvTimeoutError
};

use nanika_protocol::{Message, PROTOCOL_NAME, read_frame};

use crate::{
    ExtensionContext, ExtensionError, ExtensionHandler, ProtocolSender, runtime::_RuntimeInput,
    runtime::event_channel
};

const INPUT_CHANNEL_CAPACITY: usize = 16;

/// Single-process extension runtime managing framed stdin/stdout, initialization handshake,
/// query cancellation flags, worker event multiplexing and deadlock-free shutdown.
pub struct ExtensionRuntime;

impl ExtensionRuntime {
    /// Runs `handler` connected to standard input and standard output.
    pub fn run<H: ExtensionHandler>(handler: H) -> Result<(), Box<dyn std::error::Error>> {
        Self::run_with_io(stdin(), stdout(), handler)
    }

    /// Runs `handler` against arbitrary `input` and `output` streams for in-process testing.
    pub fn run_with_io<H, R, W>(
        input: R,
        output: W,
        mut handler: H
    ) -> Result<(), Box<dyn std::error::Error>>
    where
        H: ExtensionHandler,
        R: Read + Send + 'static,
        W: Write + Send + 'static
    {
        let sender = ProtocolSender::new(Box::new(output));
        let (event_sender, event_receiver) = event_channel::<H::Event>(INPUT_CHANNEL_CAPACITY);
        let reader_sender = event_sender.clone()._into_raw();
        let mut ctx = ExtensionContext::new(sender, event_sender);

        // Detach the stdin reader: blocking reads can remain blocked until EOF after exit.
        let _reader = std::thread::Builder::new()
            .name("nanika-extension-input".to_owned())
            .spawn(move || _read_loop(input, reader_sender))?;

        let raw_receiver = event_receiver._into_raw();
        let result = _run_loop(&raw_receiver, &mut handler, &mut ctx);
        // Drop the receiver before invoking handler.shutdown so any worker blocked in
        // EventSender::send wakes with Disconnected instead of deadlocking thread joins.
        drop(raw_receiver);
        let shutdown_result = handler.shutdown(&mut ctx);
        let flush_result = ctx.sender().flush();
        result?;
        shutdown_result?;
        flush_result?;
        Ok(())
    }
}

fn _read_loop<E, R: Read>(input: R, sender: std::sync::mpsc::SyncSender<_RuntimeInput<E>>) {
    let mut reader = BufReader::new(input);
    let mut active_query: Option<(String, u64, Arc<AtomicBool>)> = None;
    loop {
        let message = match read_frame(&mut reader) {
            Ok(Some(message)) => message,
            Ok(None) => {
                if let Some((_, _, cancelled)) = active_query.take() {
                    cancelled.store(true, Ordering::Release);
                }
                let _ = sender.send(_RuntimeInput::ProtocolClosed);
                break;
            }
            Err(error) => {
                if let Some((_, _, cancelled)) = active_query.take() {
                    cancelled.store(true, Ordering::Release);
                }
                let _ = sender.send(_RuntimeInput::ProtocolError(error));
                break;
            }
        };

        let cancelled = match &message {
            Message::Cancel {
                request_id,
                generation
            } => {
                if let Some((active_id, active_generation, flag)) = &active_query
                    && active_id == request_id
                    && active_generation == generation
                {
                    flag.store(true, Ordering::Release);
                }
                None
            }
            Message::Query {
                request_id,
                generation,
                ..
            } => {
                if let Some((_, _, previous)) = active_query.take() {
                    previous.store(true, Ordering::Release);
                }
                let flag = Arc::new(AtomicBool::new(false));
                active_query = Some((request_id.clone(), *generation, Arc::clone(&flag)));
                Some(flag)
            }
            _ => None
        };

        if sender
            .send(_RuntimeInput::Protocol {
                message: Box::new(message),
                cancelled
            })
            .is_err()
        {
            break;
        }
    }
}

fn _run_loop<H: ExtensionHandler>(
    receiver: &std::sync::mpsc::Receiver<_RuntimeInput<H::Event>>,
    handler: &mut H,
    ctx: &mut ExtensionContext<H::Event>
) -> Result<(), Box<dyn std::error::Error>> {
    let mut initialized = false;
    loop {
        let next = match handler.poll_timeout() {
            Some(timeout) => match receiver.recv_timeout(timeout) {
                Ok(item) => Some(item),
                Err(RecvTimeoutError::Timeout) => {
                    if let Err(error) = handler.on_timeout(ctx) {
                        _handle_error(None, error, ctx)?;
                    }
                    None
                }
                Err(RecvTimeoutError::Disconnected) => break
            },
            None => match receiver.recv() {
                Ok(item) => Some(item),
                Err(_) => break
            }
        };

        if let Some(item) = next {
            match item {
                _RuntimeInput::ProtocolClosed => break,
                _RuntimeInput::ProtocolError(error) => return Err(Box::new(error)),
                _RuntimeInput::Extension(event) => {
                    if let Err(error) = handler.on_event(event, ctx) {
                        _handle_error(None, error, ctx)?;
                    }
                    if initialized && let Err(error) = handler.after_dispatch(ctx) {
                        _handle_error(None, error, ctx)?;
                    }
                }
                _RuntimeInput::Protocol { message, cancelled } => {
                    let request_id = message.request_id().map(str::to_owned);
                    let result =
                        _dispatch_message(*message, cancelled, &mut initialized, handler, ctx);
                    if let Err(error) = result {
                        _handle_error(request_id, error, ctx)?;
                    }
                    if initialized && let Err(error) = handler.after_dispatch(ctx) {
                        _handle_error(None, error, ctx)?;
                    }
                }
            }
        }

        if ctx._take_exit_requested() {
            break;
        }
    }
    Ok(())
}

fn _dispatch_message<H: ExtensionHandler>(
    message: Message,
    cancelled: Option<Arc<AtomicBool>>,
    initialized: &mut bool,
    handler: &mut H,
    ctx: &mut ExtensionContext<H::Event>
) -> Result<(), ExtensionError> {
    match message {
        Message::Initialize {
            request_id,
            protocol,
            configuration
        } => {
            if *initialized {
                ctx.send_error(
                    Some(request_id),
                    "already_initialized",
                    "error-already-initialized",
                    None
                )?;
                return Ok(());
            }
            if protocol != PROTOCOL_NAME {
                ctx.send_error(
                    Some(request_id),
                    "unsupported_protocol",
                    "error-unsupported-protocol",
                    Some("the requested extension protocol is unsupported")
                )?;
                return Ok(());
            }
            handler.initialize(&request_id, configuration, ctx)?;
            *initialized = true;
            ctx.send(&Message::Initialized {
                request_id,
                protocol
            })?;
            handler.on_initialized(ctx)?;
            Ok(())
        }
        message if !*initialized => {
            ctx.send_error(
                message.request_id().map(str::to_owned),
                "not_initialized",
                "error-not-initialized",
                Some("initialize must be the first request")
            )?;
            Ok(())
        }
        Message::Query {
            request_id,
            generation,
            query,
            incremental
        } => handler.on_query(
            request_id,
            generation,
            query,
            incremental,
            cancelled.expect("query frame carries cancellation flag"),
            ctx
        ),
        Message::Invoke {
            request_id,
            generation,
            entry_id,
            action_id
        } => handler.on_invoke(request_id, generation, entry_id, action_id, ctx),
        Message::ViewEvent {
            request_id,
            generation,
            view_id,
            revision,
            event
        } => handler.on_view_event(request_id, generation, view_id, revision, event, ctx),
        Message::ViewClose {
            request_id,
            view_id
        } => handler.on_view_close(request_id, view_id, ctx),
        Message::TextRead {
            request_id,
            generation,
            view_id,
            read
        } => handler.on_text_read(request_id, generation, view_id, read, ctx),
        Message::CatalogRead { request_id } => handler.on_catalog_read(request_id, ctx),
        Message::CatalogApplied { transaction } => handler.on_catalog_applied(transaction, ctx),
        Message::Refresh {
            request_id,
            generation
        } => handler.on_refresh(request_id, generation, ctx),
        Message::ConfigurationChanged {
            request_id,
            configuration
        } => handler.on_configuration_changed(request_id, configuration, ctx),
        Message::Cancel {
            request_id,
            generation
        } => handler.on_cancel(request_id, generation, ctx),
        Message::PrepareEntries {
            generation,
            entry_ids
        } => handler.on_prepare_entries(generation, entry_ids, ctx),
        Message::HostResponse {
            request_id,
            parent_request_id,
            generation,
            response
        } => handler.on_host_response(request_id, parent_request_id, generation, response, ctx),
        Message::StateResponse {
            request_id,
            response
        } => handler.on_state_response(request_id, response, ctx),
        Message::Error { request_id, error } => handler.on_host_error(request_id, error, ctx),
        other => handler.on_unexpected_message(other, ctx)
    }
}

fn _handle_error<E>(
    request_id: Option<String>,
    error: ExtensionError,
    ctx: &mut ExtensionContext<E>
) -> Result<(), Box<dyn std::error::Error>> {
    match error {
        ExtensionError::Protocol(protocol) => {
            ctx.send_protocol_error(request_id, protocol)?;
            Ok(())
        }
        ExtensionError::Frame(frame) => Err(Box::new(frame)),
        ExtensionError::Fatal(fatal) => Err(fatal)
    }
}
