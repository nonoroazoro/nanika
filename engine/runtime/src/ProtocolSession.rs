use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use nanika_extension_package::ExtensionProtocol;
use nanika_protocol::{ExtensionConfiguration, FrameError, Message, PROTOCOL_NAME};

use crate::{
    ConfigurationCompletion, ConfigurationProgressHandler, ExtensionCommand,
    ExtensionConnectionExit, ExtensionInput, ExtensionInstance, ExtensionInterruption,
    ExtensionLimits, ExtensionNotifier, ExtensionStateAccess, ExtensionStateConnection,
    ExtensionStateWorker, ExtensionWrite, HostServiceHandler, InvocationRequest, ProcessTransport,
    RefreshCompletion, ReplyDemuxer, SupervisorError, TextReadCompletion, TransportControl,
    TransportParts, ViewInvalidationNotifier
};

type ReceivePoll = Option<Option<Message>>;

const OUTPUT_OVERFLOW_MESSAGE: &str = "Extension protocol output queue overflowed.";

/// Supervised wire-protocol session shared by built-in and external extensions.
pub struct ProtocolSession {
    _localization: Option<Arc<nanika_localization::ResourceSet>>,
    connection_exit: Arc<ExtensionConnectionExit>,
    candidate_changes: ExtensionNotifier,
    view_invalidations: ViewInvalidationNotifier,
    replies: Arc<ReplyDemuxer>,
    _background_work: Arc<AtomicBool>,
    output_overflowed: Arc<AtomicBool>,
    initialized: bool,
    query_generation: Option<u64>,
    clean_exit: bool,
    shutdown_requested: Arc<AtomicBool>,
    control: Box<dyn TransportControl>,
    input: Option<ExtensionInput>,
    output: Option<Receiver<Result<Option<Message>, FrameError>>>,
    reader_thread: Option<JoinHandle<()>>,
    extension_id: Option<String>,
    host_services: Option<Arc<dyn HostServiceHandler>>,
    _state_connection: Arc<ExtensionStateConnection>,
    _state_worker: Option<ExtensionStateWorker>
}

impl ProtocolSession {
    pub fn spawn(program: impl AsRef<Path>) -> io::Result<Self> {
        Self::spawn_with(
            program,
            std::iter::empty::<OsString>(),
            ExtensionLimits::default()
        )
    }

    pub fn spawn_with(
        program: impl AsRef<Path>,
        arguments: impl IntoIterator<Item = OsString>,
        limits: ExtensionLimits
    ) -> io::Result<Self> {
        let command = ExtensionCommand {
            program: program.as_ref().to_path_buf(),
            arguments: arguments.into_iter().collect(),
            environment: Vec::new()
        };
        Self::spawn_command(command, limits)
    }

    pub fn spawn_protocol(
        protocol: ExtensionProtocol,
        program: impl AsRef<Path>,
        arguments: impl IntoIterator<Item = OsString>,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        limits: ExtensionLimits
    ) -> io::Result<Self> {
        let parts = ProcessTransport::spawn_with_protocol(
            protocol,
            ExtensionCommand {
                program: program.as_ref().to_path_buf(),
                arguments: arguments.into_iter().collect(),
                environment: environment.into_iter().collect()
            },
            limits
        )?;
        Self::from_transport(parts, Arc::new(Mutex::new(None)))
    }

    pub(crate) fn spawn_command(
        command: ExtensionCommand,
        limits: ExtensionLimits
    ) -> io::Result<Self> {
        let parts = ProcessTransport::spawn(command, limits)?;
        Self::from_transport(parts, Arc::new(Mutex::new(None)))
    }

    pub(crate) fn from_transport(
        mut parts: TransportParts,
        candidate_changes: ExtensionNotifier
    ) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(parts.limits.frame_queue_capacity.max(1));
        let view_invalidations: ViewInvalidationNotifier = Arc::new(Mutex::new(None));
        let changes = Arc::clone(&candidate_changes);
        let invalidations = Arc::clone(&view_invalidations);
        let replies = Arc::new(ReplyDemuxer::default());
        let reader_replies = Arc::clone(&replies);
        let connection_exit = Arc::new(ExtensionConnectionExit::default());
        let reader_exit = Arc::clone(&connection_exit);
        let state_connection = Arc::new(ExtensionStateConnection::default());
        let reader_state = Arc::clone(&state_connection);
        let background_work = Arc::new(AtomicBool::new(false));
        let reader_work = Arc::clone(&background_work);
        let output_overflowed = Arc::new(AtomicBool::new(false));
        let reader_overflow = Arc::clone(&output_overflowed);
        let mut frame_reader = parts.reader;

        let reader_thread = match std::thread::Builder::new()
            .name("nanika-extension-protocol".to_owned())
            .spawn(move || {
                let mut overflowed = false;
                loop {
                    let Some(frame) = reader_state.dispatch(frame_reader.read_frame()) else {
                        continue;
                    };
                    // Dispatch replies to independent owners before queueing for the main loop.
                    if reader_replies.dispatch(&frame) {
                        continue;
                    }
                    if let Ok(Some(Message::BackgroundWorkChanged { active })) = &frame {
                        reader_work.store(*active, Ordering::Release);
                        continue;
                    }
                    if matches!(frame, Ok(Some(Message::CandidatesChanged))) {
                        let notify = changes
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .clone();
                        if let Some(notify) = notify {
                            notify();
                        }
                        continue;
                    }
                    if let Ok(Some(Message::ViewsChanged { text })) = &frame {
                        let notify = invalidations
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .clone();
                        if let Some(notify) = notify {
                            notify(text.clone());
                        }
                        continue;
                    }
                    let finished = !matches!(frame, Ok(Some(_)));
                    let failure = match &frame {
                        Err(error) => error.to_string(),
                        _ => "Extension protocol output closed.".to_owned()
                    };
                    match sender.try_send(frame) {
                        Ok(()) => {
                            if finished {
                                reader_exit.finish(failure);
                                break;
                            }
                        }
                        Err(mpsc::TrySendError::Full(_)) => {
                            // Never stall the reader thread on an uncooperative or flooded producer.
                            reader_overflow.store(true, Ordering::Release);
                            overflowed = true;
                            reader_exit.finish(OUTPUT_OVERFLOW_MESSAGE.to_owned());
                            break;
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => {
                            reader_exit.finish(failure);
                            break;
                        }
                    }
                }
                reader_state.disconnect();
                if overflowed {
                    reader_replies.fail_overflow(OUTPUT_OVERFLOW_MESSAGE.to_owned());
                } else {
                    reader_replies.fail_closed();
                }
            }) {
            Ok(thread) => thread,
            Err(error) => {
                let _ = parts.control.terminate();
                let _ = parts.input.close();
                return Err(error);
            }
        };

        Ok(Self {
            _localization: None,
            connection_exit,
            candidate_changes,
            view_invalidations,
            replies,
            _background_work: background_work,
            output_overflowed,
            initialized: false,
            query_generation: None,
            clean_exit: false,
            shutdown_requested: Arc::new(AtomicBool::new(false)),
            control: parts.control,
            input: Some(parts.input),
            output: Some(receiver),
            reader_thread: Some(reader_thread),
            extension_id: None,
            host_services: None,
            _state_connection: state_connection,
            _state_worker: None
        })
    }

    pub(crate) fn set_localization(
        &mut self,
        resources: Option<Arc<nanika_localization::ResourceSet>>
    ) {
        self._localization = resources;
    }

    pub(crate) fn background_work(&self) -> Arc<AtomicBool> {
        Arc::clone(&self._background_work)
    }

    pub(crate) fn observe_exit(&self, observer: Arc<dyn Fn(String) + Send + Sync>) {
        self.connection_exit.observe(observer);
    }

    pub(crate) fn set_candidate_notifier(&mut self, notify: Arc<dyn Fn() + Send + Sync>) {
        *self
            .candidate_changes
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(notify);
    }

    pub(crate) fn set_view_invalidation_notifier(
        &mut self,
        notify: Arc<dyn Fn(nanika_protocol::TextInvalidation) + Send + Sync>
    ) {
        *self
            .view_invalidations
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(notify);
    }

    pub(crate) fn set_host_services(
        &mut self,
        extension_id: String,
        host_services: Arc<dyn HostServiceHandler>
    ) {
        self.extension_id = Some(extension_id);
        self.host_services = Some(host_services);
    }

    pub(crate) fn set_shutdown_signal(&mut self, signal: Arc<AtomicBool>) {
        self.shutdown_requested = signal;
    }

    pub(crate) fn set_state_service(
        &mut self,
        extension_id: String,
        instance: Arc<ExtensionInstance>,
        access: Option<ExtensionStateAccess>
    ) -> io::Result<()> {
        if self._state_worker.is_some() {
            return Err(io::Error::other(
                "extension state service is already configured"
            ));
        }
        let input = self
            .input
            .as_ref()
            .ok_or_else(|| io::Error::other("extension input closed"))?;
        let (worker, dispatcher) = ExtensionStateWorker::spawn(
            extension_id,
            instance,
            access,
            input
                .sender()
                .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "extension input closed"))?
                .clone()
        )?;
        self._state_connection.attach(dispatcher);
        self._state_worker = Some(worker);
        Ok(())
    }

    /// Read after cleanup has drained diagnostic output.
    pub(crate) fn failure_details(&self) -> Option<String> {
        let stderr = self.stderr_tail();
        (!stderr.trim().is_empty()).then(|| format!("stderr: {stderr}"))
    }

    pub fn initialize(&mut self, request_id: impl Into<String>) -> Result<(), SupervisorError> {
        self.initialize_with_configuration(request_id, ExtensionConfiguration::default())
    }

    pub fn initialize_with_configuration(
        &mut self,
        request_id: impl Into<String>,
        configuration: ExtensionConfiguration
    ) -> Result<(), SupervisorError> {
        if self.initialized {
            return Err(SupervisorError::UnexpectedMessage(
                "extension is already initialized; configuration requires an explicit update"
                    .into()
            ));
        }
        let request_id = request_id.into();
        if let Err(error) = self._send(Message::Initialize {
            request_id: request_id.clone(),
            protocol: PROTOCOL_NAME.to_owned(),
            configuration
        }) {
            let _ = self.terminate();
            return Err(error);
        }
        let result = match self._receive() {
            Err(error) => Err(error),
            Ok(Some(Message::Initialized {
                request_id: response_id,
                protocol
            })) if response_id == request_id && protocol == PROTOCOL_NAME => {
                self.initialized = true;
                Ok(())
            }
            Ok(Some(Message::Error {
                request_id: response_id,
                error
            })) => Err(_extension_reported_error(
                "initialize",
                &request_id,
                response_id.as_deref(),
                error,
                self._localization.as_deref()
            )),
            Ok(Some(message)) => Err(SupervisorError::UnexpectedMessage(format!("{message:?}"))),
            Ok(None) => Err(SupervisorError::ChannelClosed)
        };
        if result.is_err() {
            let _ = self.terminate();
        }
        result
    }

    pub fn query(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        query: impl Into<String>
    ) -> Result<Vec<nanika_protocol::Candidate>, SupervisorError> {
        let mut latest = Vec::new();
        self._query_with_mode(
            request_id,
            generation,
            query,
            false,
            |update| {
                latest = update.entries;
                Ok(())
            },
            || false
        )?;
        Ok(latest)
    }

    pub fn query_incremental(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        query: impl Into<String>,
        publish: impl FnMut(nanika_protocol::CandidateUpdate) -> Result<(), SupervisorError>,
        should_cancel: impl FnMut() -> bool
    ) -> Result<bool, SupervisorError> {
        self._query_with_mode(request_id, generation, query, true, publish, should_cancel)
    }

    pub(crate) fn prepare_entries(
        &mut self,
        generation: u64,
        entry_ids: Vec<String>
    ) -> Result<(), SupervisorError> {
        self._send(Message::PrepareEntries {
            generation,
            entry_ids
        })
    }

    pub fn invoke(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        entry_id: impl Into<String>,
        action_id: impl Into<String>
    ) -> Result<(), SupervisorError> {
        self.invoke_interruptible(
            InvocationRequest::new(request_id, generation, entry_id, action_id),
            || ExtensionInterruption::None
        )
        .map(|_| ())
    }

    pub fn invoke_interruptible(
        &mut self,
        invocation: InvocationRequest,
        mut interruption: impl FnMut() -> ExtensionInterruption
    ) -> Result<nanika_protocol::NavigationEffect, SupervisorError> {
        self._admit_operation(interruption(), "action")?;
        self._ensure_initialized()?;
        let InvocationRequest {
            request_id,
            generation,
            entry_id,
            action_id
        } = invocation;
        self._send(Message::Invoke {
            request_id: request_id.clone(),
            generation,
            entry_id,
            action_id
        })?;
        let mut cancellation_sent = false;
        loop {
            match interruption() {
                ExtensionInterruption::None => {}
                ExtensionInterruption::Cancel if !cancellation_sent => {
                    self._send(Message::Cancel {
                        request_id: request_id.clone(),
                        generation
                    })?;
                    cancellation_sent = true;
                }
                ExtensionInterruption::Cancel => {}
                ExtensionInterruption::Terminate => {
                    self.terminate()?;
                    return Err(SupervisorError::Terminated("action"));
                }
            }
            let message = match self._poll_receive(Duration::from_millis(25))? {
                Some(message) => message,
                None => continue
            };
            match message {
                Some(Message::Result {
                    request_id: response_id,
                    generation: response_generation,
                    effect
                }) if response_id == request_id && response_generation == generation => {
                    nanika_localization::validate_navigation_presentation(
                        &effect,
                        self._localization.as_deref()
                    )
                    .map_err(SupervisorError::UnexpectedMessage)?;
                    return Ok(effect);
                }
                Some(Message::HostRequest {
                    request_id: service_request_id,
                    parent_request_id,
                    generation: service_generation,
                    request
                }) if parent_request_id == request_id && service_generation == generation => {
                    self._handle_host_request(
                        service_request_id,
                        parent_request_id,
                        service_generation,
                        request,
                        &mut interruption
                    )?;
                }
                Some(Message::Error {
                    request_id: response_id,
                    error
                }) => {
                    if response_id.as_deref() == Some(&request_id) && error.code == "cancelled" {
                        return Err(SupervisorError::Cancelled("action"));
                    }
                    return Err(_extension_reported_error(
                        "action",
                        &request_id,
                        response_id.as_deref(),
                        error,
                        self._localization.as_deref()
                    ));
                }
                Some(_) => {}
                None => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    pub fn refresh(
        &mut self,
        request_id: impl Into<String>,
        generation: u64
    ) -> Result<(), SupervisorError> {
        let (completion, response) = mpsc::sync_channel(1);
        self.start_refresh(
            request_id.into(),
            generation,
            Box::new(move |result| {
                let _ = completion.send(result);
            })
        );
        response
            .recv()
            .map_err(|_| SupervisorError::ChannelClosed)?
    }

    pub fn apply_configuration(
        &mut self,
        request_id: impl Into<String>,
        configuration: ExtensionConfiguration
    ) -> Result<(), SupervisorError> {
        self._ensure_initialized()?;
        let request_id = request_id.into();
        self._send(Message::ConfigurationChanged {
            request_id: request_id.clone(),
            configuration
        })?;
        self._receive_configuration_applied(request_id)
    }

    pub(crate) fn start_configuration_update(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        progress: ConfigurationProgressHandler,
        completion: ConfigurationCompletion
    ) {
        if let Err(error) = self._ensure_initialized() {
            completion(Err(error));
            return;
        }
        if !self.replies.register_configuration(
            request_id.clone(),
            progress,
            self._localization.clone(),
            completion
        ) {
            return;
        }
        if let Err(error) = self._send(Message::ConfigurationChanged {
            request_id,
            configuration
        }) {
            self.replies.fail_configuration(error);
        }
    }

    pub(crate) fn start_text_read(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        read: nanika_protocol::SourceRead,
        completion: TextReadCompletion
    ) {
        if let Err(error) = self._ensure_initialized() {
            completion(Err(error));
            return;
        }
        if let Err(error) = read.validate() {
            completion(Err(SupervisorError::UnexpectedMessage(error)));
            return;
        }
        if !self.replies.register_text_read(
            request_id.clone(),
            generation,
            read.clone(),
            self._localization.clone(),
            completion
        ) {
            return;
        }
        if let Err(error) = self._send(Message::TextRead {
            request_id,
            generation,
            view_id,
            read
        }) {
            self.replies.fail_text_read(error);
        }
    }

    pub(crate) fn start_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        completion: RefreshCompletion
    ) {
        if let Err(error) = self._ensure_initialized() {
            completion(Err(error));
            return;
        }
        if !self.replies.register_refresh(
            request_id.clone(),
            generation,
            self._localization.clone(),
            completion
        ) {
            return;
        }
        if let Err(error) = self._send(Message::Refresh {
            request_id,
            generation
        }) {
            self.replies.fail_refresh(error);
        }
    }

    pub(crate) fn read_catalog(
        &mut self,
        request_id: String
    ) -> Result<nanika_protocol::CatalogBatch, SupervisorError> {
        self._ensure_initialized()?;
        self._send(Message::CatalogRead {
            request_id: request_id.clone()
        })?;
        match self._receive()? {
            Some(Message::CatalogBatch {
                request_id: response,
                batch
            }) if response == request_id => {
                for entry in &batch.entries {
                    nanika_localization::validate_action_presentation(
                        &entry.actions,
                        self._localization.as_deref()
                    )
                    .map_err(SupervisorError::UnexpectedMessage)?;
                }
                Ok(batch)
            }
            Some(Message::Error {
                request_id: response_id,
                error
            }) => Err(_extension_reported_error(
                "catalog",
                &request_id,
                response_id.as_deref(),
                error,
                self._localization.as_deref()
            )),
            None => Err(SupervisorError::ChannelClosed),
            _ => Err(SupervisorError::UnexpectedMessage(
                "expected correlated catalog batch".into()
            ))
        }
    }

    pub(crate) fn acknowledge_catalog(&mut self, transaction: u64) -> Result<(), SupervisorError> {
        self._send(Message::CatalogApplied { transaction })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn view_event_interruptible(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        view_id: impl Into<String>,
        revision: u64,
        event: nanika_protocol::ViewEvent,
        mut interruption: impl FnMut() -> ExtensionInterruption
    ) -> Result<
        (
            u64,
            nanika_protocol::NavigationEffect,
            Option<nanika_protocol::View>
        ),
        SupervisorError
    > {
        self._admit_operation(interruption(), "view event")?;
        self._ensure_initialized()?;
        let request_id = request_id.into();
        let view_id = view_id.into();
        self._send(Message::ViewEvent {
            request_id: request_id.clone(),
            generation,
            view_id: view_id.clone(),
            revision,
            event: event.clone()
        })?;
        let mut cancellation_sent = false;
        loop {
            match interruption() {
                ExtensionInterruption::None => {}
                ExtensionInterruption::Cancel if !cancellation_sent => {
                    self._send(Message::Cancel {
                        request_id: request_id.clone(),
                        generation
                    })?;
                    cancellation_sent = true;
                }
                ExtensionInterruption::Cancel => {}
                ExtensionInterruption::Terminate => {
                    self.terminate()?;
                    return Err(SupervisorError::Terminated("view event"));
                }
            }
            let message = match self._poll_receive(Duration::from_millis(25))? {
                Some(message) => message,
                None => continue
            };
            match message {
                Some(Message::ViewUpdated {
                    request_id: response_id,
                    generation: response_generation,
                    view_id: response_view_id,
                    revision: response_revision,
                    effect,
                    view
                }) if response_id == request_id
                    && response_generation == generation
                    && response_view_id == view_id =>
                {
                    nanika_localization::validate_navigation_presentation(
                        &effect,
                        self._localization.as_deref()
                    )
                    .map_err(SupervisorError::UnexpectedMessage)?;
                    nanika_protocol::validate_view_revision(response_revision)
                        .map_err(SupervisorError::UnexpectedMessage)?;
                    if let Some(view) = &view {
                        if response_revision <= revision {
                            return Err(SupervisorError::UnexpectedMessage(
                                "extension view revision did not advance".to_owned()
                            ));
                        }
                        nanika_localization::validate_view_presentation(
                            view,
                            self._localization.as_deref()
                        )
                        .map_err(SupervisorError::UnexpectedMessage)?;
                    } else if response_revision != revision {
                        return Err(SupervisorError::UnexpectedMessage(
                            "extension view revision changed without a replacement view".to_owned()
                        ));
                    }
                    event
                        .validate_response(view.as_ref())
                        .map_err(SupervisorError::UnexpectedMessage)?;
                    return Ok((response_revision, effect, view));
                }
                Some(Message::HostRequest {
                    request_id: service_request_id,
                    parent_request_id,
                    generation: service_generation,
                    request
                }) if parent_request_id == request_id && service_generation == generation => {
                    self._handle_host_request(
                        service_request_id,
                        parent_request_id,
                        service_generation,
                        request,
                        &mut interruption
                    )?;
                }
                Some(Message::Error {
                    request_id: response_id,
                    error
                }) => {
                    if response_id.as_deref() == Some(&request_id) && error.code == "cancelled" {
                        return Err(SupervisorError::Cancelled("view event"));
                    }
                    return Err(_extension_reported_error(
                        "view event",
                        &request_id,
                        response_id.as_deref(),
                        error,
                        self._localization.as_deref()
                    ));
                }
                Some(_) => {}
                None => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    pub(crate) fn close_view(
        &mut self,
        request_id: impl Into<String>,
        view_id: impl Into<String>
    ) -> Result<(), SupervisorError> {
        self._ensure_initialized()?;
        let request_id = request_id.into();
        let view_id = view_id.into();
        self._send(Message::ViewClose {
            request_id: request_id.clone(),
            view_id: view_id.clone()
        })?;
        loop {
            match self._receive()? {
                Some(Message::ViewClosed {
                    request_id: response_id,
                    view_id: response_view_id
                }) if response_id == request_id && response_view_id == view_id => return Ok(()),
                Some(Message::Error {
                    request_id: response_id,
                    error
                }) => {
                    return Err(_extension_reported_error(
                        "view close",
                        &request_id,
                        response_id.as_deref(),
                        error,
                        self._localization.as_deref()
                    ));
                }
                Some(_) => {}
                None => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    pub fn ensure_running(&mut self) -> Result<(), SupervisorError> {
        if self.output_overflowed.load(Ordering::Acquire) {
            let _ = self.terminate();
            return Err(SupervisorError::UnexpectedMessage(
                OUTPUT_OVERFLOW_MESSAGE.to_owned()
            ));
        }
        if let Some(detail) = self.control.check_running()? {
            return Err(SupervisorError::UnexpectedMessage(detail));
        }
        Ok(())
    }

    pub fn stderr_tail(&self) -> String {
        self.control.stderr_tail()
    }

    pub fn terminate(&mut self) -> io::Result<()> {
        self.initialized = false;
        self.output.take();
        let mut first_error = self.control.terminate().err();
        self._state_connection.disconnect();
        self._state_connection.close();
        if let Some(input) = self.input.take()
            && let Err(error) = input.close()
        {
            first_error.get_or_insert(error);
        }
        if let Err(error) = self._join_threads() {
            first_error.get_or_insert(error);
        }
        if first_error.is_none() {
            self._background_work.store(false, Ordering::Release);
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Close host input only after accepted operations have settled. EOF asks the
    /// extension to drain its durable work; only a successful exit completes stop.
    pub fn shutdown(&mut self) -> Result<(), SupervisorError> {
        self._check_shutdown()?;
        self._state_connection.close();
        if let Some(input) = self.input.as_mut() {
            input.close_sender();
        }
        while !self.input.as_ref().is_none_or(ExtensionInput::is_finished) {
            self._check_shutdown()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(input) = self.input.take() {
            input.close()?;
        }
        let mut failure = None;
        loop {
            match self._receive()? {
                Some(Message::Error { error, .. }) => {
                    failure.get_or_insert_with(|| {
                        prepare_extension_error(error, self._localization.as_deref())
                    });
                }
                Some(_) => {}
                None => break
            }
        }
        let shutdown = &self.shutdown_requested;
        let status = match self.control.wait_exit(&mut || {
            if shutdown.load(Ordering::Acquire) {
                Err(SupervisorError::Terminated("application shutdown"))
            } else {
                Ok(())
            }
        }) {
            Ok(status) => status,
            Err(SupervisorError::Terminated(operation)) => {
                self.terminate()?;
                return Err(SupervisorError::Terminated(operation));
            }
            Err(error) => return Err(error)
        };
        self.output.take();
        self._join_threads()?;
        self._background_work.store(false, Ordering::Release);
        self.clean_exit = status.is_none_or(|exit| exit.success());
        if let Some(exit) = status
            && !exit.success()
        {
            failure.get_or_insert(SupervisorError::UnexpectedMessage(format!(
                "extension exited with {exit}; stderr: {}",
                self.stderr_tail()
            )));
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(())
        }
    }

    fn _query_with_mode(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        query: impl Into<String>,
        incremental: bool,
        mut publish: impl FnMut(nanika_protocol::CandidateUpdate) -> Result<(), SupervisorError>,
        mut should_cancel: impl FnMut() -> bool
    ) -> Result<bool, SupervisorError> {
        self._ensure_initialized()?;
        // A request consumes its baseline until every accepted response has been published.
        // Cancellation, transport, validation and publication failures all require a new baseline.
        let incremental = incremental && self.query_generation.take() == Some(generation);
        self.query_generation = None;
        let request_id = request_id.into();
        self._send(Message::Query {
            incremental,
            request_id: request_id.clone(),
            generation,
            query: query.into()
        })?;
        let mut cancellation_sent = false;
        loop {
            if should_cancel() && !cancellation_sent {
                self._send(Message::Cancel {
                    request_id: request_id.clone(),
                    generation
                })?;
                cancellation_sent = true;
            }
            let message = match self._poll_receive(Duration::from_millis(25))? {
                Some(message) => message,
                None => continue
            };
            match message {
                Some(Message::Snapshot {
                    request_id: response_id,
                    generation: response_generation,
                    complete,
                    replace,
                    removed,
                    entries
                }) if response_id == request_id && response_generation == generation => {
                    for entry in &entries {
                        nanika_localization::validate_action_presentation(
                            &entry.actions,
                            self._localization.as_deref()
                        )
                        .map_err(SupervisorError::UnexpectedMessage)?;
                        if !entry
                            .actions
                            .iter()
                            .any(|action| action.id == entry.action_id)
                        {
                            return Err(SupervisorError::UnexpectedMessage(
                                "candidate default action is not declared".to_owned()
                            ));
                        }
                    }
                    if !cancellation_sent {
                        if !incremental && !replace {
                            return Err(SupervisorError::UnexpectedMessage(
                                "query requires a replacement snapshot".to_owned()
                            ));
                        }
                        publish(nanika_protocol::CandidateUpdate {
                            complete,
                            replace,
                            removed,
                            entries
                        })?;
                    }
                    if complete {
                        if !cancellation_sent {
                            self.query_generation = Some(generation);
                        }
                        return Ok(!cancellation_sent);
                    }
                }
                Some(Message::Error {
                    request_id: response_id,
                    error
                }) => {
                    if cancellation_sent && response_id.as_deref() == Some(&request_id) {
                        if error.code != "cancelled" {
                            tracing::warn!(%request_id, %error, "superseded query failed");
                        }
                        return Ok(false);
                    }
                    return Err(_extension_reported_error(
                        "query",
                        &request_id,
                        response_id.as_deref(),
                        error,
                        self._localization.as_deref()
                    ));
                }
                Some(_) => {}
                None => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    fn _check_shutdown(&mut self) -> Result<(), SupervisorError> {
        if self.shutdown_requested.load(Ordering::Acquire) {
            self.terminate()?;
            return Err(SupervisorError::Terminated("application shutdown"));
        }
        Ok(())
    }

    fn _send(&mut self, message: Message) -> Result<(), SupervisorError> {
        self._check_shutdown()?;
        let (completion, completed) = mpsc::sync_channel(1);
        let mut pending = Some(ExtensionWrite {
            message,
            completion
        });
        loop {
            self._check_shutdown()?;
            let sender = self
                .input
                .as_ref()
                .and_then(ExtensionInput::sender)
                .ok_or(SupervisorError::ChannelClosed)?;
            match sender.try_send(pending.take().unwrap()) {
                Ok(()) => break,
                Err(mpsc::TrySendError::Full(write)) => {
                    pending = Some(write);
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    return Err(SupervisorError::ChannelClosed);
                }
            }
        }
        loop {
            self._check_shutdown()?;
            // This is shutdown observation, not an operation deadline. No write expires.
            match completed.recv_timeout(Duration::from_millis(25)) {
                Ok(result) => return result.map_err(SupervisorError::Protocol),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    fn _poll_receive(&mut self, interval: Duration) -> Result<ReceivePoll, SupervisorError> {
        self._check_shutdown()?;
        if self.output_overflowed.load(Ordering::Acquire) {
            let _ = self.terminate();
            return Err(SupervisorError::UnexpectedMessage(
                OUTPUT_OVERFLOW_MESSAGE.to_owned()
            ));
        }
        match self
            .output
            .as_ref()
            .ok_or(SupervisorError::ChannelClosed)?
            .recv_timeout(interval)
        {
            Ok(frame) => {
                if self.output_overflowed.load(Ordering::Acquire) {
                    let _ = self.terminate();
                    return Err(SupervisorError::UnexpectedMessage(
                        OUTPUT_OVERFLOW_MESSAGE.to_owned()
                    ));
                }
                frame.map(Some).map_err(SupervisorError::Protocol)
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                if self.output_overflowed.load(Ordering::Acquire) {
                    let _ = self.terminate();
                    Err(SupervisorError::UnexpectedMessage(
                        OUTPUT_OVERFLOW_MESSAGE.to_owned()
                    ))
                } else {
                    Err(SupervisorError::ChannelClosed)
                }
            }
        }
    }

    fn _receive(&mut self) -> Result<Option<Message>, SupervisorError> {
        // All protocol waits poll for explicit shutdown here; operations never expire.
        loop {
            if let Some(message) = self._poll_receive(Duration::from_millis(25))? {
                return Ok(message);
            }
        }
    }

    fn _join_threads(&mut self) -> io::Result<()> {
        let mut failure = None;
        if let Some(thread) = self.reader_thread.take()
            && thread.join().is_err()
        {
            failure = Some(io::Error::other("extension protocol reader panicked"));
        }
        if let Err(error) = self.control.join_stderr() {
            failure.get_or_insert(error);
        }
        if let Some(worker) = self._state_worker.take()
            && let Err(error) = worker.join()
        {
            failure.get_or_insert(error);
        }
        failure.map_or(Ok(()), Err)
    }

    fn _ensure_initialized(&self) -> Result<(), SupervisorError> {
        if self.initialized {
            Ok(())
        } else {
            Err(SupervisorError::UnexpectedMessage(
                "extension is not initialized".to_owned()
            ))
        }
    }

    fn _receive_configuration_applied(
        &mut self,
        request_id: String
    ) -> Result<(), SupervisorError> {
        loop {
            match self._receive()? {
                Some(Message::ConfigurationApplied {
                    request_id: response_id
                }) if response_id == request_id => return Ok(()),
                Some(Message::Error {
                    request_id: response_id,
                    error
                }) => {
                    return Err(_extension_reported_error(
                        "configuration",
                        &request_id,
                        response_id.as_deref(),
                        error,
                        self._localization.as_deref()
                    ));
                }
                Some(_) => {}
                None => return Err(SupervisorError::ChannelClosed)
            }
        }
    }

    fn _handle_host_request(
        &mut self,
        request_id: String,
        parent_request_id: String,
        generation: u64,
        request: nanika_protocol::HostServiceRequest,
        interruption: &mut impl FnMut() -> ExtensionInterruption
    ) -> Result<(), SupervisorError> {
        use nanika_protocol::{HostServiceFailure, HostServiceFailureKind, HostServiceResponse};

        match interruption() {
            ExtensionInterruption::None => {}
            ExtensionInterruption::Cancel => {
                return self._send(Message::HostResponse {
                    request_id,
                    parent_request_id,
                    generation,
                    response: HostServiceResponse::Failed {
                        failure: HostServiceFailure::new(
                            HostServiceFailureKind::Cancelled,
                            "action was cancelled before host service admission"
                        )
                    }
                });
            }
            ExtensionInterruption::Terminate => {
                self.terminate()?;
                return Err(SupervisorError::Terminated("host service admission"));
            }
        }
        // Preparation may read resources. Recheck interruption after it, before
        // the prepared request transfers responsibility to the native service.
        let services = self.host_services.clone();
        let prepared = self
            .extension_id
            .as_deref()
            .zip(services.as_deref())
            .ok_or_else(|| "host services are unavailable".to_owned())
            .and_then(|(extension_id, services)| {
                services.prepare(extension_id, request, interruption)
            })
            .map_err(|detail| HostServiceFailure::new(HostServiceFailureKind::Rejected, detail));
        let receiver = match prepared {
            Ok(prepared) => match interruption() {
                ExtensionInterruption::None => prepared.admit().map_err(|detail| {
                    HostServiceFailure::new(HostServiceFailureKind::Rejected, detail)
                }),
                ExtensionInterruption::Cancel => {
                    return self._send(Message::HostResponse {
                        request_id,
                        parent_request_id,
                        generation,
                        response: HostServiceResponse::Failed {
                            failure: HostServiceFailure::new(
                                HostServiceFailureKind::Cancelled,
                                "action was cancelled before host service admission"
                            )
                        }
                    });
                }
                ExtensionInterruption::Terminate => {
                    drop(prepared);
                    self.terminate()?;
                    return Err(SupervisorError::Terminated("host service admission"));
                }
            },
            Err(error) => {
                self._admit_operation(interruption(), "host service preparation")?;
                Err(error)
            }
        };
        let result = match receiver {
            Ok(receiver) => loop {
                match interruption() {
                    ExtensionInterruption::None => {}
                    // Accepted side effects cannot be retracted; deliver their outcome before cancellation.
                    ExtensionInterruption::Cancel => {}
                    ExtensionInterruption::Terminate => {
                        self.terminate()?;
                        return Err(SupervisorError::Terminated("host service"));
                    }
                }
                match receiver.recv_timeout(Duration::from_millis(25)) {
                    Ok(result) => {
                        break result.map_err(|detail| {
                            HostServiceFailure::new(HostServiceFailureKind::Failed, detail)
                        });
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => {
                        break Err(HostServiceFailure::new(
                            HostServiceFailureKind::Unconfirmed,
                            "host service closed before replying"
                        ));
                    }
                }
            },
            Err(error) => Err(error)
        };
        self._send(Message::HostResponse {
            request_id,
            parent_request_id,
            generation,
            response: match result {
                Ok(response) => response,
                Err(failure) => HostServiceResponse::Failed { failure }
            }
        })
    }

    fn _admit_operation(
        &mut self,
        interruption: ExtensionInterruption,
        operation: &'static str
    ) -> Result<(), SupervisorError> {
        match interruption {
            ExtensionInterruption::None => Ok(()),
            ExtensionInterruption::Cancel => Err(SupervisorError::Cancelled(operation)),
            ExtensionInterruption::Terminate => {
                self.terminate()?;
                Err(SupervisorError::Terminated(operation))
            }
        }
    }
}

impl Drop for ProtocolSession {
    fn drop(&mut self) {
        if !self.clean_exit {
            let _ = self.terminate();
        }
    }
}

fn _extension_reported_error(
    operation: &str,
    expected_request_id: &str,
    response_request_id: Option<&str>,
    error: nanika_protocol::ProtocolError,
    resources: Option<&nanika_localization::ResourceSet>
) -> SupervisorError {
    if response_request_id == Some(expected_request_id) {
        return prepare_extension_error(error, resources);
    }
    let correlation = match response_request_id {
        Some(response) => format!(
            "uncorrelated error response for request {response} while waiting for {expected_request_id}"
        ),
        None => format!(
            "uncorrelated error response without a request id while waiting for {expected_request_id}"
        )
    };
    SupervisorError::UnexpectedMessage(format!(
        "{correlation}: extension {operation} failed with {error}"
    ))
}

pub(crate) fn prepare_extension_error(
    error: nanika_protocol::ProtocolError,
    resources: Option<&nanika_localization::ResourceSet>
) -> SupervisorError {
    match nanika_localization::PreparedError::new(
        error,
        resources,
        nanika_platform::target_platform().as_str()
    ) {
        Ok(error) => SupervisorError::Reported(Box::new(error)),
        Err(error) => SupervisorError::UnexpectedMessage(format!(
            "invalid extension error presentation: {error}"
        ))
    }
}

#[cfg(test)]
#[path = "../tests/ProtocolSession/errors.rs"]
mod error_tests;
