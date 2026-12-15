use super::{
    acp::{self, AcpConnection, AcpMessage, AcpRpcError},
    config::{AcpConfigState, AcpPendingControl},
    updates::{self, PermissionDecision, UpdateMapper, UpdateTarget}
};
use crate::{
    ProviderAccount, ProviderMessage, ProviderSessionSnapshot, ProviderTurnOutcome,
    adapter_support,
    session::{SessionCommand, SessionEvent, SessionLocator}
};
use futures_channel::{
    mpsc::{self, Receiver},
    oneshot
};
use futures_lite::{
    StreamExt,
    future::race,
    io::{AsyncRead, AsyncWrite}
};
use nanika_protocol::{ConversationMessageRole, ViewMetadata};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    future::Future,
    io,
    path::PathBuf,
    time::{Duration, Instant}
};

const MAX_PENDING_CONTROLS: usize = 32;
const MAX_ACTIVE_PROMPTS: usize = 8;
const RESTORE_MAX_BYTES: u64 = 64 * 1024 * 1024;
const RESTORE_MAX_DURATION: Duration = Duration::from_secs(60);

struct ActivePrompt {
    submission: u32,
    prompt: crate::ProviderPrompt
}

struct AcpState {
    session_id: String,
    directory: PathBuf,
    draft_unused: bool,
    resumable_published: bool,
    supports_image: bool,
    config: AcpConfigState,
    pending_controls: BTreeMap<u32, AcpPendingControl>,
    pending_prompts: crate::PendingPromptQueue,
    mapper: UpdateMapper
}

impl AcpState {
    fn metadata(&self) -> Vec<ViewMetadata> {
        acp::policy_metadata(self.config.modes.as_ref())
    }

    fn snapshot(&self) -> ProviderSessionSnapshot {
        let mut snapshot =
            ProviderSessionSnapshot::new(self.session_id.clone()).controls(self.config.controls());
        if let Some(modes) = &self.config.modes {
            snapshot = snapshot.modes(modes.clone());
        }
        snapshot
    }
}

pub(super) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    directory: PathBuf,
    initial: Option<SessionLocator>,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> io::Result<()>,
    mut shutdown: oneshot::Receiver<()>
) -> io::Result<()> {
    let mut connection = acp::connection(reader, writer);
    let mut request = 0u32;

    let init_result = match _race_shutdown(
        &mut shutdown,
        acp::initialize(&mut connection, &mut request)
    )
    .await
    {
        Ok(result) => result,
        Err(ShutdownOrIo::Shutdown) => return Ok(()),
        Err(ShutdownOrIo::Io(error)) => {
            if acp::is_auth_error(&error) {
                adapter_support::publish_event(
                    &events,
                    SessionEvent::Account(Ok(ProviderAccount::SignInRequired))
                )?;
            }
            return Err(error);
        }
    };

    adapter_support::publish_event(
        &events,
        SessionEvent::Account(Ok(acp::parse_account(&init_result)))
    )?;
    let supports_image = acp::supports_image(&init_result);

    let mut state = match initial {
        Some(locator) => {
            match _restore(
                &mut connection,
                &mut request,
                locator,
                supports_image,
                &events,
                &mut shutdown
            )
            .await
            {
                Ok(Some(state)) => state,
                Ok(None) => return Ok(()),
                Err(error) => {
                    if acp::is_auth_error(&error) {
                        adapter_support::publish_event(
                            &events,
                            SessionEvent::Account(Ok(ProviderAccount::SignInRequired))
                        )?;
                    }
                    return Err(error);
                }
            }
        }
        None => {
            match _create_draft(
                &mut connection,
                &mut request,
                directory,
                supports_image,
                &events,
                &mut shutdown
            )
            .await
            {
                Ok(Some(state)) => state,
                Ok(None) => return Ok(()),
                Err(error) => {
                    if acp::is_auth_error(&error) {
                        adapter_support::publish_event(
                            &events,
                            SessionEvent::Account(Ok(ProviderAccount::SignInRequired))
                        )?;
                    }
                    return Err(error);
                }
            }
        }
    };

    let outcome = _event_loop(
        &mut connection,
        &mut request,
        &mut commands,
        &mut state,
        &events,
        &mut shutdown
    )
    .await;

    if state.draft_unused {
        let _ = _close_unused_draft(&mut connection, &mut request, &state.session_id).await;
    }

    outcome
}

enum ShutdownOrIo {
    Shutdown,
    Io(io::Error)
}

async fn _race_shutdown<T>(
    shutdown: &mut oneshot::Receiver<()>,
    future: impl Future<Output = io::Result<T>>
) -> Result<T, ShutdownOrIo> {
    enum Wake<T> {
        Shutdown,
        Done(io::Result<T>)
    }
    match race(
        async {
            let _ = shutdown.await;
            Wake::Shutdown
        },
        async { Wake::Done(future.await) }
    )
    .await
    {
        Wake::Shutdown => Err(ShutdownOrIo::Shutdown),
        Wake::Done(Ok(value)) => Ok(value),
        Wake::Done(Err(error)) => Err(ShutdownOrIo::Io(error))
    }
}

async fn _create_draft<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    directory: PathBuf,
    supports_image: bool,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>
) -> io::Result<Option<AcpState>> {
    if !directory.is_absolute() || !directory.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select an existing absolute conversation directory."
        ));
    }
    let cwd = directory.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select a valid UTF-8 conversation directory."
        )
    })?;

    let mut mapper = UpdateMapper::default();
    let mut pending_notifications = Vec::new();
    let result = match _race_shutdown(
        shutdown,
        acp::exchange_observed(
            connection,
            request,
            "session/new",
            json!({"cwd": cwd, "mcpServers": []}),
            |method, params| {
                if method == "session/update" {
                    pending_notifications.push(params.clone());
                }
                Ok(())
            }
        )
    )
    .await
    {
        Ok(result) => result,
        Err(ShutdownOrIo::Shutdown) => return Ok(None),
        Err(ShutdownOrIo::Io(error)) => return Err(error)
    };

    let session_id = result
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && !id.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        })
        .ok_or_else(|| io::Error::other("Antigravity returned an invalid session identifier."))?
        .to_owned();

    let mut config = AcpConfigState::default();
    let _ = config.apply_response(&result);

    adapter_support::publish_event(
        events,
        SessionEvent::Draft {
            directory: directory.clone(),
            reset: false
        }
    )?;
    adapter_support::publish_event(
        events,
        SessionEvent::DraftConfigured {
            config: config.controls(),
            modes: config.modes.clone(),
            metadata: acp::policy_metadata(config.modes.as_ref())
        }
    )?;

    for params in pending_notifications {
        let _ = mapper.handle_notification(
            &params,
            UpdateTarget {
                session_id: &session_id,
                replaying: false,
                draft: true,
                turn_id: None,
                config: &mut config
            },
            events
        )?;
    }

    Ok(Some(AcpState {
        session_id,
        directory,
        draft_unused: true,
        resumable_published: false,
        supports_image,
        config,
        pending_controls: BTreeMap::new(),
        pending_prompts: crate::PendingPromptQueue::new(),
        mapper
    }))
}

async fn _restore<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    locator: SessionLocator,
    supports_image: bool,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>
) -> io::Result<Option<AcpState>> {
    locator.validate().map_err(io::Error::other)?;
    adapter_support::publish_event(
        events,
        SessionEvent::Loading {
            session: locator.session_id.clone()
        }
    )?;

    let mut mapper = UpdateMapper::default();
    let mut config = AcpConfigState::default();

    let id = acp::next_id(request)?;
    let start_bytes = connection.received_bytes();
    let overall_deadline = Instant::now() + RESTORE_MAX_DURATION;
    if let Err(error) = match _race_shutdown(
        shutdown,
        connection.request(
            id,
            "session/load",
            json!({
                "sessionId": locator.session_id,
                "cwd": locator.directory,
                "mcpServers": []
            })
        )
    )
    .await
    {
        Ok(()) => Ok(()),
        Err(ShutdownOrIo::Shutdown) => return Ok(None),
        Err(ShutdownOrIo::Io(error)) => Err(error)
    } {
        _publish_load_error(events, &locator, &error)?;
        return Err(error);
    }

    let result = loop {
        enum LoadWake {
            Shutdown,
            Timeout,
            Message(io::Result<AcpMessage>)
        }

        let idle_deadline = Instant::now() + acp::CONTROL_TIMEOUT;
        let deadline = idle_deadline.min(overall_deadline);
        let wake = race(
            async {
                let _ = (&mut *shutdown).await;
                LoadWake::Shutdown
            },
            race(
                async { LoadWake::Message(connection.next().await) },
                async {
                    async_io::Timer::at(deadline).await;
                    LoadWake::Timeout
                }
            )
        )
        .await;

        match wake {
            LoadWake::Shutdown => return Ok(None),
            LoadWake::Timeout => {
                let error = io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Antigravity session restore timed out waiting for updates."
                );
                _publish_load_error(events, &locator, &error)?;
                return Err(error);
            }
            LoadWake::Message(Err(error)) => {
                _publish_load_error(events, &locator, &error)?;
                return Err(error);
            }
            LoadWake::Message(Ok(message)) => {
                if connection.received_bytes().saturating_sub(start_bytes) > RESTORE_MAX_BYTES {
                    let error =
                        io::Error::other("Antigravity session restore exceeded byte budget.");
                    _publish_load_error(events, &locator, &error)?;
                    return Err(error);
                }
                match message {
                    AcpMessage::Response {
                        id: response,
                        result
                    } if response.as_u64() == Some(u64::from(id)) => match result {
                        Ok(value) => break value,
                        Err(rpc_error) => {
                            let error = io::Error::other(rpc_error);
                            _publish_load_error(events, &locator, &error)?;
                            return Err(error);
                        }
                    },
                    AcpMessage::Response { .. } => {
                        let error =
                            io::Error::other("Unexpected Antigravity response ID during load.");
                        _publish_load_error(events, &locator, &error)?;
                        return Err(error);
                    }
                    AcpMessage::Notification { method, params } => {
                        if method == "session/update" {
                            let _ = mapper.handle_notification(
                                &params,
                                UpdateTarget {
                                    session_id: &locator.session_id,
                                    replaying: true,
                                    draft: false,
                                    turn_id: None,
                                    config: &mut config
                                },
                                events
                            )?;
                        }
                    }
                    AcpMessage::Request { id, .. } => {
                        match _respond_checked(
                            connection,
                            shutdown,
                            id,
                            Err(AcpRpcError {
                                code: -32601,
                                message: "Cannot authorize server requests while loading session."
                                    .into(),
                                data: None
                            })
                        )
                        .await
                        {
                            Ok(true) => {}
                            Ok(false) => return Ok(None),
                            Err(error) => {
                                _publish_load_error(events, &locator, &error)?;
                                return Err(error);
                            }
                        }
                    }
                }
            }
        }
    };

    let _ = config.apply_response(&result);
    mapper.reset();

    let state = AcpState {
        session_id: locator.session_id.clone(),
        directory: locator.directory.clone(),
        draft_unused: false,
        resumable_published: true,
        supports_image,
        config,
        pending_controls: BTreeMap::new(),
        pending_prompts: crate::PendingPromptQueue::new(),
        mapper
    };

    let snapshot = state.snapshot();
    adapter_support::publish_event(
        events,
        SessionEvent::Loaded {
            session: locator.session_id,
            directory: locator.directory,
            metadata: state.metadata(),
            result: Ok(Box::new(snapshot))
        }
    )?;

    Ok(Some(state))
}

async fn _event_loop<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    commands: &mut Receiver<SessionCommand>,
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>
) -> io::Result<()> {
    loop {
        if let Some(next_prompt) = state.pending_prompts.pop_front() {
            if _run_turn(
                &mut TurnContext {
                    connection,
                    request,
                    commands,
                    shutdown
                },
                state,
                next_prompt,
                events
            )
            .await?
            .is_none()
            {
                return Ok(());
            }
            continue;
        }
        enum IdleWake {
            Shutdown,
            Command(Option<SessionCommand>),
            Message(io::Result<AcpMessage>)
        }

        let wake = race(
            async {
                let _ = (&mut *shutdown).await;
                IdleWake::Shutdown
            },
            race(async { IdleWake::Command(commands.next().await) }, async {
                IdleWake::Message(connection.next().await)
            })
        )
        .await;

        let command = match wake {
            IdleWake::Shutdown | IdleWake::Command(None) => return Ok(()),
            IdleWake::Message(Err(error)) => return Err(error),
            IdleWake::Message(Ok(message)) => {
                if !_handle_idle_message(connection, state, events, shutdown, message).await? {
                    return Ok(());
                }
                continue;
            }
            IdleWake::Command(Some(command)) => command
        };

        match command {
            SessionCommand::SetConfig { config, value } => {
                let resolved = state
                    .config
                    .resolve_config_rpc(&state.session_id, &config, &value);
                if !_idle_resolve_and_configure(
                    connection, request, state, events, shutdown, resolved
                )
                .await?
                {
                    return Ok(());
                }
            }
            SessionCommand::SetMode { mode } => {
                let resolved = state.config.resolve_mode_rpc(&state.session_id, &mode);
                if !_idle_resolve_and_configure(
                    connection, request, state, events, shutdown, resolved
                )
                .await?
                {
                    return Ok(());
                }
            }
            SessionCommand::Prompt { submission, text } => {
                if _run_turn(
                    &mut TurnContext {
                        connection,
                        request,
                        commands,
                        shutdown
                    },
                    state,
                    (submission, text),
                    events
                )
                .await?
                .is_none()
                {
                    return Ok(());
                }
            }
            SessionCommand::Stop => {}
            SessionCommand::Rename { submission, title } => {
                adapter_support::reject_rename(
                    events,
                    submission,
                    title,
                    "Antigravity does not support renaming conversations here."
                )?;
            }
            SessionCommand::New | SessionCommand::Load { .. } | SessionCommand::History { .. } => {
                return Err(io::Error::other(
                    "Navigation or history command sent to session transport."
                ));
            }
        }
    }
}

struct TurnContext<'a, R, W> {
    connection: &'a mut AcpConnection<R, W>,
    request: &'a mut u32,
    commands: &'a mut Receiver<SessionCommand>,
    shutdown: &'a mut oneshot::Receiver<()>
}

async fn _run_turn<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    ctx: &mut TurnContext<'_, R, W>,
    state: &mut AcpState,
    initial: (u32, crate::ProviderPrompt),
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<Option<()>> {
    let TurnContext {
        connection,
        request,
        commands,
        shutdown
    } = ctx;
    let (submission, prompt) = initial;
    let prompt_display = crate::adapter_support::prompt_display_text(&prompt);
    if prompt_display.trim().is_empty() {
        adapter_support::publish_event(
            events,
            SessionEvent::Rejected {
                submission,
                reason: "Invalid Antigravity prompt submission."
            }
        )?;
        return Ok(Some(()));
    }

    state.mapper.reset();
    let prompt_req_id = acp::next_id(request)?;
    let blocks = acp::prompt_blocks(&prompt, state.supports_image);
    match _race_shutdown(
        shutdown,
        connection.request(
            prompt_req_id,
            "session/prompt",
            json!({
                "sessionId": state.session_id,
                "prompt": blocks
            })
        )
    )
    .await
    {
        Ok(()) => {}
        Err(ShutdownOrIo::Shutdown) => return Ok(None),
        Err(ShutdownOrIo::Io(error)) if error.kind() == io::ErrorKind::InvalidInput => {
            adapter_support::publish_event(
                events,
                SessionEvent::Rejected {
                    submission,
                    reason: "Prompt or attachment exceeds Antigravity message limits."
                }
            )?;
            return Ok(Some(()));
        }
        Err(ShutdownOrIo::Io(error)) => return Err(error)
    }

    if state.draft_unused {
        state.draft_unused = false;
        adapter_support::publish_event(
            events,
            SessionEvent::Created(
                Box::new(state.snapshot()),
                state.directory.clone(),
                state.metadata()
            )
        )?;
    }

    let initial_submission = submission;
    let turn_id = format!("turn-{submission}");
    _publish_acp_user(
        events,
        &state.session_id,
        submission,
        &turn_id,
        prompt_display
    )?;

    let started = Instant::now();
    let mut stopping = false;
    let mut cancel_deadline: Option<Instant> = None;
    let mut pending_permissions: Vec<(String, Value)> = Vec::new();
    let mut active_prompts: BTreeMap<u32, ActivePrompt> = BTreeMap::new();
    active_prompts.insert(prompt_req_id, ActivePrompt { submission, prompt });
    let (replies_tx, mut replies_rx) = mpsc::channel::<PermissionDecision>(8);

    loop {
        enum TurnWake {
            Shutdown,
            Message(io::Result<AcpMessage>),
            Command(Option<SessionCommand>),
            Reply(Option<PermissionDecision>),
            CancelTimeout
        }

        let wake = race(
            async {
                let _ = (&mut *shutdown).await;
                TurnWake::Shutdown
            },
            race(
                async { TurnWake::Message(connection.next().await) },
                race(
                    async { TurnWake::Command(commands.next().await) },
                    race(async { TurnWake::Reply(replies_rx.next().await) }, async {
                        match cancel_deadline {
                            Some(deadline) => {
                                async_io::Timer::at(deadline).await;
                                TurnWake::CancelTimeout
                            }
                            None => std::future::pending().await
                        }
                    })
                )
            )
        )
        .await;

        match wake {
            TurnWake::Shutdown | TurnWake::Command(None) => return Ok(None),
            TurnWake::CancelTimeout => {
                adapter_support::clear_permissions(
                    events,
                    &mut pending_permissions,
                    |(native_id, _)| native_id
                )?;
                for active in active_prompts.into_values() {
                    adapter_support::publish_event(
                        events,
                        SessionEvent::Finished {
                            submission: active.submission,
                            result: Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "Antigravity did not confirm cancellation in time."
                            ))
                        }
                    )?;
                }
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Antigravity turn cancellation timed out."
                ));
            }
            TurnWake::Command(Some(command)) => match command {
                SessionCommand::Stop => {
                    state.pending_prompts.drain_cancelled(events)?;
                    if !stopping {
                        stopping = true;
                        for (native_id, id) in pending_permissions.drain(..) {
                            if !_respond_checked(
                                connection,
                                shutdown,
                                id,
                                Ok(updates::permission_outcome(
                                    &crate::ProviderPermissionDecision::Cancelled
                                ))
                            )
                            .await?
                            {
                                return Ok(None);
                            }
                            adapter_support::publish_event(
                                events,
                                SessionEvent::PermissionResolved { native_id }
                            )?;
                        }
                        match _race_shutdown(
                            shutdown,
                            connection.notify(
                                "session/cancel",
                                Some(json!({"sessionId": state.session_id}))
                            )
                        )
                        .await
                        {
                            Ok(()) => {}
                            Err(ShutdownOrIo::Shutdown) => return Ok(None),
                            Err(ShutdownOrIo::Io(error)) => return Err(error)
                        }
                        cancel_deadline = Some(Instant::now() + acp::CONTROL_TIMEOUT);
                    }
                }
                SessionCommand::SetConfig { config, value } => {
                    let resolved =
                        state
                            .config
                            .resolve_config_rpc(&state.session_id, &config, &value);
                    if !_queue_control_request(
                        connection, request, state, events, shutdown, resolved
                    )
                    .await?
                    {
                        return Ok(None);
                    }
                }
                SessionCommand::SetMode { mode } => {
                    let resolved = state.config.resolve_mode_rpc(&state.session_id, &mode);
                    if !_queue_control_request(
                        connection, request, state, events, shutdown, resolved
                    )
                    .await?
                    {
                        return Ok(None);
                    }
                }
                SessionCommand::Rename { submission, title } => {
                    adapter_support::reject_rename(
                        events,
                        submission,
                        title,
                        "Antigravity does not support renaming conversations here."
                    )?;
                }
                SessionCommand::Prompt {
                    submission: queued,
                    text
                } => {
                    let prompt_display = crate::adapter_support::prompt_display_text(&text);
                    if prompt_display.trim().is_empty() {
                        adapter_support::publish_event(
                            events,
                            SessionEvent::Steered {
                                submission: queued,
                                result: Err(io::Error::new(
                                    io::ErrorKind::InvalidInput,
                                    "Invalid Antigravity prompt submission."
                                ))
                            }
                        )?;
                        continue;
                    }
                    if active_prompts.len() + state.pending_prompts.len() >= MAX_ACTIVE_PROMPTS {
                        adapter_support::publish_event(
                            events,
                            SessionEvent::Steered {
                                submission: queued,
                                result: Err(io::Error::other(
                                    "Too many queued Antigravity messages."
                                ))
                            }
                        )?;
                        continue;
                    }
                    if stopping || !state.pending_prompts.is_empty() {
                        state.pending_prompts.insert_ordered(queued, text);
                        continue;
                    }
                    let steer_req_id = acp::next_id(request)?;
                    let steer_blocks = acp::prompt_blocks(&text, state.supports_image);
                    match _race_shutdown(
                        shutdown,
                        connection.request(
                            steer_req_id,
                            "session/prompt",
                            json!({
                                "sessionId": state.session_id,
                                "prompt": steer_blocks
                            })
                        )
                    )
                    .await
                    {
                        Ok(()) => {
                            _publish_acp_user(
                                events,
                                &state.session_id,
                                queued,
                                &turn_id,
                                prompt_display
                            )?;
                            active_prompts.insert(
                                steer_req_id,
                                ActivePrompt {
                                    submission: queued,
                                    prompt: text
                                }
                            );
                        }
                        Err(ShutdownOrIo::Shutdown) => return Ok(None),
                        Err(ShutdownOrIo::Io(error))
                            if error.kind() == io::ErrorKind::InvalidInput =>
                        {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Steered {
                                    submission: queued,
                                    result: Err(io::Error::new(
                                        io::ErrorKind::InvalidInput,
                                        "Prompt or attachment exceeds Antigravity message limits."
                                    ))
                                }
                            )?;
                        }
                        Err(ShutdownOrIo::Io(error)) => return Err(error)
                    }
                }
                _ => {}
            },
            TurnWake::Reply(Some(decision)) => {
                if stopping {
                    continue;
                }
                let native_id = updates::permission_key(&decision.id);
                let Some(pos) = pending_permissions
                    .iter()
                    .position(|(id, _)| id == &native_id)
                else {
                    continue;
                };
                pending_permissions.remove(pos);
                let payload = match decision.decision {
                    Ok(choice) => Ok(updates::permission_outcome(&choice)),
                    Err(message) => Err(AcpRpcError {
                        code: -32602,
                        message,
                        data: None
                    })
                };
                match _race_shutdown(shutdown, connection.respond(decision.id, payload)).await {
                    Ok(()) => {}
                    Err(ShutdownOrIo::Shutdown) => return Ok(None),
                    Err(ShutdownOrIo::Io(error)) => return Err(error)
                }
            }
            TurnWake::Reply(None) => {
                return Err(io::Error::other(
                    "Antigravity permission reply channel closed unexpectedly."
                ));
            }
            TurnWake::Message(Err(error)) => return Err(error),
            TurnWake::Message(Ok(message)) => match message {
                AcpMessage::Notification { method, params } => {
                    if method == "session/update"
                        && state.mapper.handle_notification(
                            &params,
                            UpdateTarget {
                                session_id: &state.session_id,
                                replaying: false,
                                draft: false,
                                turn_id: Some(&turn_id),
                                config: &mut state.config
                            },
                            events
                        )?
                    {
                        _mark_resumable(state, events)?;
                    }
                }
                AcpMessage::Request { id, method, params } => {
                    if method == "session/request_permission" {
                        if stopping {
                            if !_respond_checked(
                                connection,
                                shutdown,
                                id,
                                Ok(updates::permission_outcome(
                                    &crate::ProviderPermissionDecision::Cancelled
                                ))
                            )
                            .await?
                            {
                                return Ok(None);
                            }
                            continue;
                        }
                        let key = updates::permission_key(&id);
                        if pending_permissions.len() >= 8
                            || pending_permissions
                                .iter()
                                .any(|(existing, _)| existing == &key)
                        {
                            if !_respond_checked(
                                connection,
                                shutdown,
                                id,
                                Err(AcpRpcError {
                                    code: -32000,
                                    message: "Too many concurrent permission requests.".into(),
                                    data: None
                                })
                            )
                            .await?
                            {
                                return Ok(None);
                            }
                            continue;
                        }
                        match updates::build_permission_event(
                            id.clone(),
                            &params,
                            &state.session_id,
                            &replies_tx
                        ) {
                            Ok(event) => {
                                _mark_resumable(state, events)?;
                                if let SessionEvent::Permission { native_id, .. } = &event {
                                    pending_permissions.push((native_id.clone(), id));
                                }
                                adapter_support::publish_event(events, event)?;
                            }
                            Err(rpc_error) => {
                                if !_respond_checked(connection, shutdown, id, Err(rpc_error))
                                    .await?
                                {
                                    return Ok(None);
                                }
                            }
                        }
                    } else if !_respond_checked(
                        connection,
                        shutdown,
                        id,
                        Err(AcpRpcError {
                            code: -32601,
                            message: "Unsupported ACP host request.".into(),
                            data: None
                        })
                    )
                    .await?
                    {
                        return Ok(None);
                    }
                }
                AcpMessage::Response { id, result } => {
                    let Some(req_num) = id.as_u64().and_then(|value| u32::try_from(value).ok())
                    else {
                        continue;
                    };
                    if let Some(active) = active_prompts.remove(&req_num) {
                        if !active_prompts.is_empty() {
                            match result {
                                Ok(_) => {
                                    state.mapper.reset();
                                    _mark_resumable(state, events)?;
                                    adapter_support::publish_event(
                                        events,
                                        SessionEvent::Steered {
                                            submission: active.submission,
                                            result: Ok(())
                                        }
                                    )?;
                                }
                                Err(rpc_error)
                                    if stopping
                                        && (_is_concurrent_prompt_error(&rpc_error)
                                            || rpc_error.code == -32800) =>
                                {
                                    adapter_support::publish_event(
                                        events,
                                        SessionEvent::Finished {
                                            submission: active.submission,
                                            result: Ok(ProviderTurnOutcome::Cancelled)
                                        }
                                    )?;
                                }
                                Err(rpc_error) => {
                                    if !stopping && _is_concurrent_prompt_error(&rpc_error) {
                                        state
                                            .pending_prompts
                                            .insert_ordered(active.submission, active.prompt);
                                        continue;
                                    }
                                    let io_err = io::Error::other(rpc_error);
                                    if acp::is_auth_error(&io_err) {
                                        adapter_support::publish_event(
                                            events,
                                            SessionEvent::Account(Ok(
                                                ProviderAccount::SignInRequired
                                            ))
                                        )?;
                                    }
                                    adapter_support::publish_event(
                                        events,
                                        SessionEvent::Steered {
                                            submission: active.submission,
                                            result: Err(io_err)
                                        }
                                    )?;
                                }
                            }
                            continue;
                        }
                        if let Err(ref rpc_error) = result
                            && !stopping
                            && active.submission != initial_submission
                            && _is_concurrent_prompt_error(rpc_error)
                        {
                            adapter_support::clear_permissions(
                                events,
                                &mut pending_permissions,
                                |(native_id, _)| native_id
                            )?;
                            let duration_ms = u64::try_from(started.elapsed().as_millis()).ok();
                            adapter_support::publish_event(
                                events,
                                SessionEvent::TurnTiming {
                                    session: state.session_id.clone(),
                                    turn_id: turn_id.clone(),
                                    duration_ms
                                }
                            )?;
                            state
                                .pending_prompts
                                .insert_ordered(active.submission, active.prompt);
                            return Ok(Some(()));
                        }
                        adapter_support::clear_permissions(
                            events,
                            &mut pending_permissions,
                            |(native_id, _)| native_id
                        )?;
                        let duration_ms = u64::try_from(started.elapsed().as_millis()).ok();
                        adapter_support::publish_event(
                            events,
                            SessionEvent::TurnTiming {
                                session: state.session_id.clone(),
                                turn_id: turn_id.clone(),
                                duration_ms
                            }
                        )?;
                        let finished = match result {
                            Ok(value) => {
                                _mark_resumable(state, events)?;
                                let cancelled =
                                    match value.get("stopReason").and_then(Value::as_str) {
                                        Some("cancelled") => true,
                                        Some(_) => false,
                                        None => stopping
                                    };
                                Ok(if cancelled {
                                    ProviderTurnOutcome::Cancelled
                                } else {
                                    ProviderTurnOutcome::Completed
                                })
                            }
                            Err(rpc_error)
                                if stopping
                                    && (_is_concurrent_prompt_error(&rpc_error)
                                        || rpc_error.code == -32800) =>
                            {
                                Ok(ProviderTurnOutcome::Cancelled)
                            }
                            Err(rpc_error) => {
                                let io_err = io::Error::other(rpc_error);
                                if acp::is_auth_error(&io_err) {
                                    adapter_support::publish_event(
                                        events,
                                        SessionEvent::Account(Ok(ProviderAccount::SignInRequired))
                                    )?;
                                }
                                Err(io_err)
                            }
                        };
                        adapter_support::publish_event(
                            events,
                            SessionEvent::Finished {
                                submission: active.submission,
                                result: finished
                            }
                        )?;
                        return Ok(Some(()));
                    }
                    if let Some(control) = state.pending_controls.remove(&req_num) {
                        _apply_control_result(state, events, control, result)?;
                    }
                }
            }
        }
    }
}

async fn _queue_control_request<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>,
    resolved: Result<(&'static str, Value, AcpPendingControl), &'static str>
) -> io::Result<bool> {
    let (method, params, pending_control) = match resolved {
        Ok(resolved) => resolved,
        Err(error) => {
            adapter_support::publish_event(
                events,
                SessionEvent::Failed {
                    operation: "configure",
                    error: error.into()
                }
            )?;
            return Ok(true);
        }
    };
    if state.pending_controls.len() >= MAX_PENDING_CONTROLS {
        adapter_support::publish_event(
            events,
            SessionEvent::Failed {
                operation: "configure",
                error: "Too many pending configuration requests.".into()
            }
        )?;
        return Ok(true);
    }
    let req_id = acp::next_id(request)?;
    state.pending_controls.insert(req_id, pending_control);
    match _race_shutdown(shutdown, connection.request(req_id, method, params)).await {
        Ok(()) => Ok(true),
        Err(ShutdownOrIo::Shutdown) => Ok(false),
        Err(ShutdownOrIo::Io(error)) => Err(error)
    }
}

async fn _idle_resolve_and_configure<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>,
    resolved: Result<(&'static str, Value, AcpPendingControl), &'static str>
) -> io::Result<bool> {
    let (method, params, pending_control) = match resolved {
        Ok(resolved) => resolved,
        Err(error) => {
            adapter_support::publish_event(
                events,
                SessionEvent::Failed {
                    operation: "configure",
                    error: error.into()
                }
            )?;
            return Ok(true);
        }
    };
    _idle_configure(
        connection,
        request,
        state,
        events,
        shutdown,
        (method, params),
        |state, reply| state.config.apply_control_reply(pending_control, reply)
    )
    .await
}

async fn _idle_configure<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>,
    call: (&str, Value),
    apply: impl FnOnce(&mut AcpState, &Value)
) -> io::Result<bool> {
    let (method, params) = call;
    let mut updates_buffer = Vec::new();
    let mut other_responses = Vec::new();
    let result = match _race_shutdown(
        shutdown,
        acp::exchange_observed_with(
            connection,
            request,
            method,
            params,
            |method, params| {
                if method == "session/update" {
                    updates_buffer.push(params.clone());
                }
                Ok(())
            },
            |req_num, res| {
                other_responses.push((req_num, res));
                Ok(())
            }
        )
    )
    .await
    {
        Ok(reply) => Ok(reply),
        Err(ShutdownOrIo::Shutdown) => return Ok(false),
        Err(ShutdownOrIo::Io(error)) => Err(error)
    };

    for (req_num, res) in other_responses {
        if let Some(control) = state.pending_controls.remove(&req_num) {
            _apply_control_result(state, events, control, res)?;
        }
    }
    for params in updates_buffer {
        let _ = state.mapper.handle_notification(
            &params,
            UpdateTarget {
                session_id: &state.session_id,
                replaying: false,
                draft: state.draft_unused,
                turn_id: None,
                config: &mut state.config
            },
            events
        )?;
    }

    match result {
        Ok(reply) => {
            apply(state, &reply);
            updates::publish_configuration(
                &state.session_id,
                state.draft_unused,
                &state.config,
                events
            )?;
            Ok(true)
        }
        Err(error) => {
            adapter_support::publish_event(
                events,
                SessionEvent::Failed {
                    operation: "configure",
                    error: error.to_string()
                }
            )?;
            if acp::is_remote_error(&error) {
                Ok(true)
            } else {
                Err(error)
            }
        }
    }
}

fn _mark_resumable(
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    if !state.resumable_published {
        state.draft_unused = false;
        state.resumable_published = true;
        let locator = SessionLocator {
            session_id: state.session_id.clone(),
            directory: state.directory.clone()
        };
        adapter_support::publish_event(events, SessionEvent::Resumable { locator })?;
    }
    Ok(())
}

fn _apply_control_result(
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    control: AcpPendingControl,
    result: Result<Value, AcpRpcError>
) -> io::Result<()> {
    match result {
        Ok(reply) => {
            state.config.apply_control_reply(control, &reply);
            updates::publish_configuration(
                &state.session_id,
                state.draft_unused,
                &state.config,
                events
            )
        }
        Err(error) => adapter_support::publish_event(
            events,
            SessionEvent::Failed {
                operation: "configure",
                error: error.to_string()
            }
        )
    }
}

async fn _close_unused_draft<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    session_id: &str
) -> io::Result<()> {
    let Ok(id) = acp::next_id(request) else {
        return Ok(());
    };
    let _ = race(
        async {
            connection
                .request(id, "session/close", json!({ "sessionId": session_id }))
                .await?;
            for _ in 0..32 {
                match connection.next().await? {
                    AcpMessage::Response { id: reply_id, .. }
                        if reply_id.as_u64() == Some(u64::from(id)) =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
            Ok::<_, io::Error>(())
        },
        async {
            async_io::Timer::after(std::time::Duration::from_secs(2)).await;
            Ok(())
        }
    )
    .await;
    Ok(())
}

async fn _handle_idle_message<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    state: &mut AcpState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    shutdown: &mut oneshot::Receiver<()>,
    message: AcpMessage
) -> io::Result<bool> {
    match message {
        AcpMessage::Notification { method, params } if method == "session/update" => {
            let _ = state.mapper.handle_notification(
                &params,
                UpdateTarget {
                    session_id: &state.session_id,
                    replaying: false,
                    draft: state.draft_unused,
                    turn_id: None,
                    config: &mut state.config
                },
                events
            )?;
            Ok(true)
        }
        AcpMessage::Response { id, result } => {
            if let Some(req_num) = id.as_u64().and_then(|value| u32::try_from(value).ok())
                && let Some(control) = state.pending_controls.remove(&req_num)
            {
                _apply_control_result(state, events, control, result)?;
            }
            Ok(true)
        }
        AcpMessage::Request { id, .. } => {
            _respond_checked(
                connection,
                shutdown,
                id,
                Err(AcpRpcError {
                    code: -32601,
                    message: "No active turn to handle server request.".into(),
                    data: None
                })
            )
            .await
        }
        _ => Ok(true)
    }
}

async fn _respond_checked<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    shutdown: &mut oneshot::Receiver<()>,
    id: Value,
    result: Result<Value, AcpRpcError>
) -> io::Result<bool> {
    match _race_shutdown(shutdown, connection.respond(id, result)).await {
        Ok(()) => Ok(true),
        Err(ShutdownOrIo::Shutdown) => Ok(false),
        Err(ShutdownOrIo::Io(error)) => Err(error)
    }
}

fn _publish_load_error(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    locator: &SessionLocator,
    error: &io::Error
) -> io::Result<()> {
    adapter_support::publish_event(
        events,
        SessionEvent::Loaded {
            session: locator.session_id.clone(),
            directory: locator.directory.clone(),
            metadata: Vec::new(),
            result: Err(io::Error::new(error.kind(), error.to_string()))
        }
    )
}

fn _publish_acp_user(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    session_id: &str,
    submission: u32,
    turn_id: &str,
    text: String
) -> io::Result<()> {
    let mut user_message = ProviderMessage::new(
        format!("acp-user-{submission}"),
        ConversationMessageRole::User,
        text
    );
    user_message.turn_id = Some(turn_id.to_owned());
    adapter_support::publish_event(
        events,
        SessionEvent::Message {
            session: session_id.into(),
            message: user_message,
            append: false
        }
    )
}

fn _is_concurrent_prompt_error(rpc: &AcpRpcError) -> bool {
    let text = rpc.to_string().to_ascii_lowercase();
    text.contains("busy")
        || text.contains("already running")
        || text.contains("already in progress")
        || text.contains("already active")
        || text.contains("already processing")
        || text.contains("in progress")
        || text.contains("active turn")
        || text.contains("active prompt")
        || text.contains("concurrent")
        || text.contains("one prompt")
}

#[cfg(test)]
#[path = "../../tests/antigravity/session.rs"]
mod tests;
