//! Chat's ordinary extension boundary. The host never owns provider discovery or execution.
#[path = "ChatContext.rs"]
mod chat_context;
#[path = "ChatConversation.rs"]
mod chat_conversation;
#[path = "ChatEvent.rs"]
mod chat_event;
#[path = "ChatHistory.rs"]
mod chat_history;
#[path = "ChatMessage.rs"]
mod chat_message;
#[path = "ChatModels.rs"]
mod chat_models;
#[path = "ChatModes.rs"]
mod chat_modes;
#[path = "ChatPermission.rs"]
mod chat_permission;
#[path = "ChatProcess.rs"]
mod chat_process;
#[path = "ChatTool.rs"]
mod chat_tool;
mod default_directory;
#[path = "DiscoveryQueue.rs"]
mod discovery_queue;
#[path = "DiscoveryWorker.rs"]
mod discovery_worker;
#[path = "HistoryRequests.rs"]
mod history_requests;
#[path = "PendingSessionStart.rs"]
mod pending_session_start;
#[path = "ProviderView.rs"]
mod provider_view;
#[path = "RetainedConversation.rs"]
mod retained_conversation;
#[path = "SendCommandError.rs"]
mod send_command_error;
#[path = "SessionWorker.rs"]
mod session_worker;

use chat_event::ChatEvent;
use nanika_protocol::Message;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (send, receive) = std::sync::mpsc::sync_channel(8);
    let home = directories::UserDirs::new()
        .ok_or("user home is unavailable")?
        .home_dir()
        .to_owned();
    let resolver = nanika_platform::ExecutableResolver {
        home,
        shell: std::env::var_os("SHELL").map(Into::into),
        search_path: std::env::var_os("PATH").unwrap_or_default(),
        path_extensions: std::env::var_os("PATHEXT").unwrap_or_default()
    };
    let mut worker = discovery_worker::DiscoveryWorker::start(resolver, send.clone())?;
    let mut session = std::collections::BTreeMap::new();
    let input_send = send.clone();
    std::thread::Builder::new()
        .name("chat-input".into())
        .spawn(move || {
            let mut input = std::io::stdin().lock();
            loop {
                let message =
                    nanika_protocol::read_frame(&mut input).map(|message| message.map(Box::new));
                let terminal = !matches!(message, Ok(Some(_)));
                if input_send.send(ChatEvent::Input(message)).is_err() || terminal {
                    break;
                }
            }
        })?;
    let result = _run(&receive, &mut worker, &mut session, &send);
    // Release blocked publishers before joining the discovery owner on every exit path.
    drop(receive);
    drop(session);
    drop(worker);
    result
}

fn _run(
    receive: &std::sync::mpsc::Receiver<ChatEvent>,
    worker: &mut discovery_worker::DiscoveryWorker,
    session: &mut std::collections::BTreeMap<u64, session_worker::SessionWorker>,
    send: &std::sync::mpsc::SyncSender<ChatEvent>
) -> Result<(), Box<dyn std::error::Error>> {
    let mut process = chat_process::ChatProcess::default();
    let mut history = history_requests::HistoryRequests::default();
    let mut history_target: Option<(
        nanika_extension_chat::Provider,
        std::path::PathBuf,
        std::ffi::OsString
    )> = None;
    let mut history_closing = false;
    let mut last_active_owner = process.active_owner();
    let mut output = std::io::BufWriter::new(std::io::stdout().lock());
    loop {
        let event = match process.state_wait() {
            Some(timeout) => match receive.recv_timeout(timeout) {
                Ok(event) => Some(event),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    process.state_expired();
                    None
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break
            },
            None => match receive.recv() {
                Ok(event) => Some(event),
                Err(_) => break
            }
        };
        if let Some(event) = event {
            match event {
                ChatEvent::Input(Ok(None)) => break,
                ChatEvent::Input(Err(error)) => return Err(error.into()),
                ChatEvent::Input(Ok(Some(message))) => {
                    let message = *message;
                    if matches!(message, Message::Error { .. }) {
                        return Err("Unexpected host error outside a service response.".into());
                    }
                    let mut response = process.handle(message);
                    _sync_history_owner(&process, &mut history, &mut last_active_owner);
                    if process.take_session_close() {
                        if let Some(owner) = session.get_mut(&process.active_owner()) {
                            owner.close();
                        } else {
                            process.session_closed(None);
                        }
                    }
                    if let Some(command) =
                        _take_session_command(&mut process, &mut history, &mut last_active_owner)
                    {
                        let stopping = matches!(
                            command,
                            nanika_extension_chat::session::SessionCommand::Stop
                        );
                        let result = if command.is_read_only() {
                            history.push(process.active_owner(), command);
                            Ok(())
                        } else {
                            match session.get_mut(&process.active_owner()) {
                                Some(owner) => owner.send(command),
                                None => Err(send_command_error::SendCommandError::Disconnected(
                                    command,
                                    "Provider connection is unavailable.".to_owned()
                                ))
                            }
                        };
                        match result {
                            Ok(()) => {}
                            Err(send_command_error::SendCommandError::Full(command)) => {
                                process.requeue_command(command);
                            }
                            Err(send_command_error::SendCommandError::Disconnected(
                                command,
                                error
                            )) => {
                                if stopping {
                                    process.stop_failed(&error);
                                } else {
                                    process.command_failed(command, &error);
                                }
                            }
                        }
                    }
                    // New/load can replace the conversation without returning a worker command.
                    // Acknowledge the resulting binding, never the discarded conversation.
                    if let Some(response) = &mut response {
                        process.refresh_conversation_reply(response);
                    }
                    // Work authority precedes the acknowledgement even if the view is hidden.
                    if let Some(notice) = process.work_notice() {
                        nanika_protocol::write_frame(&mut output, &notice)?;
                    }
                    if let Some(response) = response {
                        if matches!(response, Message::ConfigurationApplied { .. }) {
                            worker.cancel();
                        }
                        nanika_protocol::write_frame(&mut output, &response)?;
                    }
                }
                ChatEvent::Discovered { ticket, result } => {
                    process.complete(ticket, result);
                    _sync_history_owner(&process, &mut history, &mut last_active_owner);
                }
                ChatEvent::Session {
                    owner: u64::MAX,
                    event
                } => {
                    if matches!(
                        *event,
                        nanika_extension_chat::session::SessionEvent::History(_)
                    ) && let Some(owner) = history.active.take()
                    {
                        process.owned_event(owner, *event);
                        _sync_history_owner(&process, &mut history, &mut last_active_owner);
                    }
                }
                ChatEvent::Session { owner, event } => {
                    process.owned_event(owner, *event);
                    _sync_history_owner(&process, &mut history, &mut last_active_owner);
                }
                ChatEvent::SessionClosed { owner, error } => {
                    // The terminal event is last in this worker's FIFO. Join it before
                    // permitting an explicit restart, so stale results cannot cross owners.
                    session.remove(&owner);
                    if owner == u64::MAX {
                        history_closing = false;
                        history_target = None;
                        if let Some((owner, event)) = history.failed(std::io::Error::other(
                            error.unwrap_or_else(|| "History connection closed.".into())
                        )) {
                            process.owned_event(owner, event);
                        }
                    } else {
                        process.owned_closed(owner, error.as_deref());
                    }
                    _sync_history_owner(&process, &mut history, &mut last_active_owner);
                }
            }
        }
        if let Some(response) = process.take_invocation_result() {
            nanika_protocol::write_frame(&mut output, &response)?;
        }
        if let Some(configuration) = process.take_discovery_request() {
            process.started(worker.request(configuration)?);
        }
        if process.take_session_close() {
            if let Some(owner) = session.get_mut(&process.active_owner()) {
                owner.close();
            } else {
                process.session_closed(None);
            }
        }
        if let Some((executable, directory, initial_session)) = process.take_session_start() {
            match session_worker::SessionWorker::start(
                process.active_owner(),
                process.provider(),
                executable,
                directory,
                initial_session,
                send.clone()
            ) {
                Ok(owner) => {
                    session.insert(process.active_owner(), owner);
                }
                Err(error) => process.session_disconnected(&error.to_string())
            }
        }
        while let Some((owner, provider, executable, directory, initial)) =
            process.take_background_start()
        {
            match session_worker::SessionWorker::start(
                owner,
                provider,
                executable,
                directory,
                initial,
                send.clone()
            ) {
                Ok(worker) => {
                    session.insert(owner, worker);
                }
                Err(error) => process.owned_closed(owner, Some(&error.to_string()))
            }
        }
        while let Some((owner, command)) = process.take_background_command() {
            if command.is_read_only() {
                history.push(owner, command);
            } else {
                let result = match session.get_mut(&owner) {
                    Some(worker) => worker.send(command),
                    None => Err(send_command_error::SendCommandError::Disconnected(
                        command,
                        "Provider connection is unavailable.".to_owned()
                    ))
                };
                match result {
                    Ok(()) => {}
                    Err(send_command_error::SendCommandError::Full(command)) => {
                        process.requeue_background_command(owner, command);
                        break;
                    }
                    Err(send_command_error::SendCommandError::Disconnected(command, error)) => {
                        process.background_command_failed(owner, command, &error);
                    }
                }
            }
        }
        while let Some(command) = process.take_read_only_command() {
            history.push(process.active_owner(), command);
        }
        if session.contains_key(&process.active_owner()) {
            while let Some(command) =
                _take_session_command(&mut process, &mut history, &mut last_active_owner)
            {
                if command.is_read_only() {
                    history.push(process.active_owner(), command);
                } else {
                    let Some(worker) = session.get_mut(&process.active_owner()) else {
                        process.requeue_command(command);
                        break;
                    };
                    match worker.send(command) {
                        Ok(()) => {}
                        Err(send_command_error::SendCommandError::Full(command)) => {
                            process.requeue_command(command);
                            break;
                        }
                        Err(send_command_error::SendCommandError::Disconnected(command, error)) => {
                            if matches!(
                                command,
                                nanika_extension_chat::session::SessionCommand::Stop
                            ) {
                                process.stop_failed(&error);
                            } else {
                                process.command_failed(command, &error);
                            }
                        }
                    }
                }
            }
        }
        if process.take_history_close() {
            if let Some(worker) = session.get_mut(&u64::MAX) {
                worker.close();
                history_closing = true;
            } else {
                history_target = None;
            }
        }
        if history.ready() {
            if let Some((executable, directory)) = process.history_connection() {
                let desired = (
                    process.provider(),
                    executable.candidate.launch_path.clone(),
                    executable.search_path.clone()
                );
                match session.entry(u64::MAX) {
                    std::collections::btree_map::Entry::Occupied(mut entry) => {
                        if !history_closing && history_target.as_ref() != Some(&desired) {
                            entry.get_mut().close();
                            history_closing = true;
                        }
                    }
                    std::collections::btree_map::Entry::Vacant(entry) if !history_closing => {
                        match session_worker::SessionWorker::start_history(
                            process.provider(),
                            executable,
                            directory,
                            send.clone()
                        ) {
                            Ok(worker) => {
                                entry.insert(worker);
                                history_target = Some(desired);
                            }
                            Err(error) => {
                                history.next();
                                if let Some((owner, event)) = history.failed(error) {
                                    process.owned_event(owner, event);
                                }
                            }
                        }
                    }
                    std::collections::btree_map::Entry::Vacant(_) => {}
                }
            } else if !session.contains_key(&u64::MAX)
                && !history_closing
                && !process.discovery_pending()
            {
                history.next();
                if let Some((owner, event)) =
                    history.failed(std::io::Error::other("Provider connection is unavailable."))
                {
                    process.owned_event(owner, event);
                }
            }
            if !history_closing
                && let Some(worker) = session.get_mut(&u64::MAX)
                && let Some(command) = history.next()
            {
                match worker.send(command) {
                    Ok(()) => {}
                    Err(send_command_error::SendCommandError::Full(command)) => {
                        history.requeue(command);
                    }
                    Err(send_command_error::SendCommandError::Disconnected(_, error)) => {
                        if let Some((owner, event)) = history.failed(std::io::Error::other(error)) {
                            process.owned_event(owner, event);
                            _sync_history_owner(&process, &mut history, &mut last_active_owner);
                        }
                    }
                }
            }
        }
        for owner in process.take_retired() {
            if let Some(worker) = session.get_mut(&owner) {
                worker.close();
            }
        }
        if let Some(notice) = process.work_notice() {
            nanika_protocol::write_frame(&mut output, &notice)?;
        }
        if let Some(request) = process.take_state_request() {
            nanika_protocol::write_frame(&mut output, &request)?;
        }
        if let Some(notice) = process.notice() {
            nanika_protocol::write_frame(&mut output, &notice)?;
        }
    }
    Ok(())
}

fn _sync_history_owner(
    process: &chat_process::ChatProcess,
    history: &mut history_requests::HistoryRequests,
    last_active_owner: &mut u64
) {
    let current = process.active_owner();
    if *last_active_owner != current {
        history.transfer(*last_active_owner, current);
        *last_active_owner = current;
    }
}

/// Move history's result authority in the same event-loop turn as its retained view.
fn _take_session_command(
    process: &mut chat_process::ChatProcess,
    history: &mut history_requests::HistoryRequests,
    last_active_owner: &mut u64
) -> Option<nanika_extension_chat::session::SessionCommand> {
    let command = process.take_session_command();
    _sync_history_owner(process, history, last_active_owner);
    command
}
