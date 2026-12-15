use super::{
    approval::{self, ControlAction, PermissionDecision},
    content::TurnContentState,
    protocol::{self, ClaudeModelSpec}
};
use crate::{
    ProviderMessage, ProviderModes, ProviderSelect, ProviderSessionSnapshot, ProviderTurnOutcome,
    adapter_support,
    session::{NdjsonStream, SessionCommand, SessionEvent, SessionLocator}
};
use futures_channel::mpsc::{self, Receiver};
use futures_lite::{
    StreamExt,
    future::race,
    io::{AsyncRead, AsyncWrite}
};
use nanika_protocol::{ConversationMessageRole, ViewMetadata};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    num::NonZeroUsize,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering}
    },
    time::{Duration, Instant}
};

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_PENDING_CONTROLS: usize = 32;
const MAX_QUEUED_PROMPTS: usize = 8;
const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
struct ClaudeControlError(String);

impl std::fmt::Display for ClaudeControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ClaudeControlError {}

enum PendingControl {
    Model(String),
    Effort(String),
    Mode(String)
}

pub(super) struct ClaudeSessionLaunch {
    pub directory: PathBuf,
    pub initial: Option<SessionLocator>,
    pub data_root: Option<PathBuf>,
    pub cancel: Arc<AtomicBool>
}

struct ClaudeState {
    directory: PathBuf,
    known_session_id: Option<String>,
    activated: bool,
    resumable_published: bool,
    model_specs: Vec<ClaudeModelSpec>,
    current_model: Option<String>,
    current_effort: Option<String>,
    committed_effort: Option<String>,
    settings_response: Option<Value>,
    modes: ProviderModes,
    pending_controls: BTreeMap<String, PendingControl>,
    pending_init_model: Option<String>,
    pending_init_mode: Option<String>,
    native_commands: Vec<String>,
    continuation_seq: u64,
    buffered_frames: VecDeque<Value>,
    pending_prompts: crate::PendingPromptQueue,
    cancel: Arc<AtomicBool>
}

impl ClaudeState {
    fn active_session_id(&self) -> Option<&str> {
        self.activated
            .then_some(self.known_session_id.as_deref())
            .flatten()
    }

    fn active_model_spec(&self) -> Option<&ClaudeModelSpec> {
        let current = self.current_model.as_deref()?;
        self.model_specs.iter().find(|spec| spec.value == current)
    }

    fn resolve_model_value(&self, raw: &str) -> Option<String> {
        if let Some(exact) = self.model_specs.iter().find(|spec| spec.value == raw) {
            return Some(exact.value.clone());
        }
        if let Some(current) = self.active_model_spec()
            && current.resolved_model.as_deref() == Some(raw)
        {
            return Some(current.value.clone());
        }
        self.model_specs
            .iter()
            .find(|spec| spec.resolved_model.as_deref() == Some(raw))
            .map(|spec| spec.value.clone())
    }

    fn controls(&self) -> Vec<ProviderSelect> {
        protocol::build_controls(
            &self.model_specs,
            self.current_model.as_deref(),
            self.current_effort.as_deref()
        )
    }

    fn refresh_effort_for_model(&mut self) {
        let Some(spec) = self.active_model_spec().cloned() else {
            return;
        };
        if !spec.supports_effort || spec.supported_efforts.is_empty() {
            return;
        }
        if let Some(committed) = &self.committed_effort {
            if spec.supported_efforts.iter().any(|lvl| lvl == committed) {
                self.current_effort = Some(committed.clone());
                return;
            }
        } else if let Some(settings) = &self.settings_response
            && let Some(discovered) =
                protocol::parse_effective_effort(settings, spec.resolved_model.as_deref())
            && spec.supported_efforts.iter().any(|lvl| lvl == &discovered)
        {
            self.current_effort = Some(discovered);
            return;
        }
        self.current_effort = spec
            .supported_efforts
            .iter()
            .find(|lvl| lvl.as_str() == "high")
            .cloned()
            .or_else(|| spec.supported_efforts.first().cloned());
    }

    fn metadata(&self) -> Vec<ViewMetadata> {
        protocol::policy_metadata(&self.modes.current_mode_id)
    }

    fn snapshot(&self, session_id: &str) -> ProviderSessionSnapshot {
        ProviderSessionSnapshot::new(session_id)
            .controls(self.controls())
            .modes(self.modes.clone())
    }
}

pub(super) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    launch: ClaudeSessionLaunch,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    let limit = NonZeroUsize::new(MAX_FRAME_BYTES).expect("non-zero frame limit");
    let mut stream = NdjsonStream::new(reader, writer, limit, "Claude Code");
    let mut next_req_id = 0u32;
    let initial = launch.initial;
    let data_root = launch.data_root;

    let mut state = ClaudeState {
        directory: initial
            .as_ref()
            .map(|locator| locator.directory.clone())
            .unwrap_or(launch.directory),
        known_session_id: None,
        activated: false,
        resumable_published: false,
        model_specs: Vec::new(),
        current_model: None,
        current_effort: None,
        committed_effort: None,
        settings_response: None,
        modes: protocol::parse_modes(None),
        pending_controls: BTreeMap::new(),
        pending_init_model: None,
        pending_init_mode: None,
        native_commands: Vec::new(),
        continuation_seq: 0,
        buffered_frames: VecDeque::new(),
        pending_prompts: crate::PendingPromptQueue::new(),
        cancel: launch.cancel
    };

    let init_response = _control_exchange(
        &mut stream,
        &mut next_req_id,
        &mut state,
        &events,
        json!({"subtype": "initialize"}),
        false
    )
    .await?;

    let account = protocol::parse_account(&init_response);
    state.model_specs = protocol::parse_model_specs(&init_response);
    state.current_model = protocol::default_model_value(&state.model_specs);
    state.modes = protocol::parse_modes(
        init_response
            .get("current_permission_mode")
            .and_then(Value::as_str)
    );
    if let Some(mode) = state.pending_init_mode.take()
        && state.modes.available_modes.iter().any(|c| c.id == mode)
    {
        state.modes.current_mode_id = mode;
    }
    if let Some(model) = state.pending_init_model.take()
        && let Some(resolved) = state.resolve_model_value(&model)
    {
        state.current_model = Some(resolved);
    }
    if state
        .model_specs
        .iter()
        .any(|spec| spec.supports_effort && !spec.supported_efforts.is_empty())
    {
        match _control_exchange(
            &mut stream,
            &mut next_req_id,
            &mut state,
            &events,
            json!({"subtype": "get_settings"}),
            false
        )
        .await
        {
            Ok(settings) => {
                state.settings_response = Some(settings);
            }
            Err(error)
                if error
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<ClaudeControlError>())
                    .is_some() => {}
            Err(error) => return Err(error)
        }
    }
    state.refresh_effort_for_model();
    let mut merged_init = protocol::parse_commands(&init_response);
    let early = std::mem::take(&mut state.native_commands);
    let _ = _merge_commands(&mut merged_init, early);
    state.native_commands = merged_init;

    adapter_support::publish_event(&events, SessionEvent::Account(Ok(account)))?;
    if !state.native_commands.is_empty() {
        adapter_support::publish_event(
            &events,
            SessionEvent::Commands(state.native_commands.clone())
        )?;
    }

    if let Some(locator) = initial {
        locator.validate().map_err(io::Error::other)?;
        if !protocol::is_valid_session_id(&locator.session_id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid Claude Code session identifier"
            ));
        }
        state.known_session_id = Some(locator.session_id.clone());
        state.activated = true;
        state.resumable_published = true;
        adapter_support::publish_event(
            &events,
            SessionEvent::Loading {
                session: locator.session_id.clone()
            }
        )?;
        if let Some(root) = data_root {
            let mut replay = super::history::replay_transcript_async(
                root,
                locator.session_id.clone(),
                Arc::clone(&state.cancel)
            )?;
            while let Some(event) = replay.events.next().await {
                if state.cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                adapter_support::publish_event(&events, event)?;
            }
            match replay.finish().await {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(()),
                Err(error) => {
                    let msg = format!("Could not replay full history: {error}");
                    let note = ProviderMessage::new(
                        format!("claude-replay-error-{}", locator.session_id),
                        ConversationMessageRole::System,
                        msg
                    );
                    adapter_support::publish_event(
                        &events,
                        SessionEvent::Message {
                            session: locator.session_id.clone(),
                            message: note,
                            append: false
                        }
                    )?;
                }
            }
        }
        if state.cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        let snapshot = state.snapshot(&locator.session_id);
        adapter_support::publish_event(
            &events,
            SessionEvent::Loaded {
                session: locator.session_id,
                directory: locator.directory,
                metadata: state.metadata(),
                result: Ok(Box::new(snapshot))
            }
        )?;
    } else {
        if !state.directory.is_absolute() || !state.directory.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select an existing absolute conversation directory."
            ));
        }
        adapter_support::publish_event(
            &events,
            SessionEvent::Draft {
                directory: state.directory.clone(),
                reset: false
            }
        )?;
        adapter_support::publish_event(
            &events,
            SessionEvent::DraftConfigured {
                config: state.controls(),
                modes: Some(state.modes.clone()),
                metadata: state.metadata()
            }
        )?;
    }

    loop {
        if state.cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(frame) = state.buffered_frames.pop_front() {
            if matches!(
                frame.get("type").and_then(Value::as_str),
                Some("stream_event" | "assistant" | "user" | "result")
            ) && !_is_sidechain(&frame)
            {
                _run_turn(
                    &mut stream,
                    &mut next_req_id,
                    &mut commands,
                    &mut state,
                    None,
                    Some(frame),
                    &events
                )
                .await?;
            } else {
                _handle_idle_frame(&mut stream, &mut state, &events, &frame).await?;
            }
            continue;
        }
        if let Some((submission, text)) = state.pending_prompts.pop_front() {
            _run_turn(
                &mut stream,
                &mut next_req_id,
                &mut commands,
                &mut state,
                Some((submission, text)),
                None,
                &events
            )
            .await?;
            continue;
        }
        enum IdleWake {
            Command(Option<SessionCommand>),
            Frame(io::Result<Value>)
        }

        let wake = race(async { IdleWake::Command(commands.next().await) }, async {
            IdleWake::Frame(stream.next_value().await)
        })
        .await;

        let command = match wake {
            IdleWake::Command(Some(command)) => command,
            IdleWake::Command(None) => return Ok(()),
            IdleWake::Frame(Ok(frame)) => {
                if matches!(
                    frame.get("type").and_then(Value::as_str),
                    Some("stream_event" | "assistant" | "user" | "result")
                ) && !_is_sidechain(&frame)
                {
                    _run_turn(
                        &mut stream,
                        &mut next_req_id,
                        &mut commands,
                        &mut state,
                        None,
                        Some(frame),
                        &events
                    )
                    .await?;
                } else {
                    _handle_idle_frame(&mut stream, &mut state, &events, &frame).await?;
                }
                continue;
            }
            IdleWake::Frame(Err(error)) => return Err(error)
        };

        match command {
            SessionCommand::SetConfig { config, value } => {
                let built = _build_config_request(&state, &config, &value);
                _apply_idle_control(&mut stream, &mut next_req_id, &mut state, &events, built)
                    .await?;
            }
            SessionCommand::SetMode { mode } => {
                let built = _build_mode_request(&state, &mode);
                _apply_idle_control(&mut stream, &mut next_req_id, &mut state, &events, built)
                    .await?;
            }
            SessionCommand::Prompt { submission, text } => {
                _run_turn(
                    &mut stream,
                    &mut next_req_id,
                    &mut commands,
                    &mut state,
                    Some((submission, text)),
                    None,
                    &events
                )
                .await?;
            }
            SessionCommand::Stop => {}
            SessionCommand::Rename { submission, title } => {
                adapter_support::reject_rename(
                    &events,
                    submission,
                    title,
                    "Claude Code does not support renaming conversations here."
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

async fn _run_turn<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    stream: &mut NdjsonStream<R, W>,
    next_req_id: &mut u32,
    commands: &mut Receiver<SessionCommand>,
    state: &mut ClaudeState,
    initial_prompt: Option<(u32, crate::ProviderPrompt)>,
    seed_frame: Option<Value>,
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    let mut pending_reconciles: VecDeque<(u32, String)> = VecDeque::new();
    let (active_submission, turn_id) = match initial_prompt {
        Some((submission, prompt)) => {
            let prompt_display = crate::adapter_support::prompt_display_text(&prompt);
            if prompt_display.trim().is_empty() {
                adapter_support::publish_event(
                    events,
                    SessionEvent::Rejected {
                        submission,
                        reason: "Invalid Claude Code prompt submission."
                    }
                )?;
                return Ok(());
            }

            let outgoing = protocol::user_message(&prompt, state.known_session_id.as_deref());
            match stream.write_value(&outgoing).await {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
                    adapter_support::publish_event(
                        events,
                        SessionEvent::Rejected {
                            submission,
                            reason: "Prompt or attachment exceeds Claude Code message limits."
                        }
                    )?;
                    return Ok(());
                }
                Err(error) => return Err(error)
            }

            let turn_id = format!("turn-{submission}");
            if let Some(sid) = state.known_session_id.clone() {
                _activate_session(state, events, &sid)?;
                _publish_user_reconcile(events, &sid, submission, &turn_id, prompt_display)?;
            } else {
                pending_reconciles.push_back((submission, prompt_display));
            }
            (Some(submission), turn_id)
        }
        None => {
            adapter_support::publish_event(events, SessionEvent::TurnStarted)?;
            state.continuation_seq += 1;
            (None, format!("turn-cont-{}", state.continuation_seq))
        }
    };

    let started = Instant::now();
    let mut content = TurnContentState::default();
    let mut stopping = false;
    let mut interrupt_req_id: Option<String> = None;
    let mut interrupt_deadline: Option<Instant> = None;
    let mut pending_permissions: Vec<String> = Vec::new();
    let mut last_api_error: Option<String> = None;
    let mut pending_seed = seed_frame;
    let (replies_tx, mut replies_rx) = mpsc::channel::<PermissionDecision>(8);

    loop {
        if state.cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        enum TurnWake {
            Frame(io::Result<Value>),
            Command(Option<SessionCommand>),
            Reply(Option<PermissionDecision>),
            InterruptTimeout
        }

        let wake = if let Some(frame) = pending_seed
            .take()
            .or_else(|| state.buffered_frames.pop_front())
        {
            TurnWake::Frame(Ok(frame))
        } else {
            race(
                async { TurnWake::Frame(stream.next_value().await) },
                race(
                    async { TurnWake::Command(commands.next().await) },
                    race(async { TurnWake::Reply(replies_rx.next().await) }, async {
                        match interrupt_deadline {
                            Some(deadline) => {
                                async_io::Timer::at(deadline).await;
                                TurnWake::InterruptTimeout
                            }
                            None => std::future::pending().await
                        }
                    })
                )
            )
            .await
        };

        match wake {
            TurnWake::InterruptTimeout => {
                adapter_support::clear_permissions(
                    events,
                    &mut pending_permissions,
                    |native_id| native_id
                )?;
                if let Some(submission) = active_submission {
                    adapter_support::publish_event(
                        events,
                        SessionEvent::Finished {
                            submission,
                            result: Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "Claude Code did not confirm cancellation in time."
                            ))
                        }
                    )?;
                } else {
                    adapter_support::publish_event(
                        events,
                        SessionEvent::TurnFinished {
                            result: Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                "Claude Code did not confirm cancellation in time."
                            ))
                        }
                    )?;
                }
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Claude Code turn interruption timed out."
                ));
            }
            TurnWake::Command(None) => return Ok(()),
            TurnWake::Command(Some(command)) => match command {
                SessionCommand::Stop => {
                    state.pending_prompts.drain_cancelled(events)?;
                    if !stopping {
                        stopping = true;
                        for req_id in pending_permissions.drain(..) {
                            stream
                                .write_value(&protocol::control_response_success(
                                    &req_id,
                                    json!({
                                        "behavior": "deny",
                                        "message": "User interrupted the turn."
                                    })
                                ))
                                .await?;
                            adapter_support::publish_event(
                                events,
                                SessionEvent::PermissionResolved { native_id: req_id }
                            )?;
                        }
                        let req_id = _next_request_id(next_req_id)?;
                        interrupt_req_id = Some(req_id.clone());
                        stream
                            .write_value(&protocol::control_request(
                                &req_id,
                                json!({"subtype": "interrupt"})
                            ))
                            .await?;
                        interrupt_deadline = Some(Instant::now() + CONTROL_TIMEOUT);
                    }
                }
                command @ (SessionCommand::SetConfig { .. } | SessionCommand::SetMode { .. }) => {
                    if stopping {
                        let error = if matches!(command, SessionCommand::SetMode { .. }) {
                            "Cannot change mode while cancelling a turn."
                        } else {
                            "Cannot change configuration while cancelling a turn."
                        };
                        adapter_support::publish_event(
                            events,
                            SessionEvent::Failed {
                                operation: "configure",
                                error: error.into()
                            }
                        )?;
                        continue;
                    }
                    let built = match &command {
                        SessionCommand::SetConfig { config, value } => {
                            _build_config_request(state, config, value)
                        }
                        SessionCommand::SetMode { mode } => _build_mode_request(state, mode),
                        _ => unreachable!()
                    };
                    let (request_payload, pending) = match built {
                        Ok(built) => built,
                        Err(error) => {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Failed {
                                    operation: "configure",
                                    error: error.into()
                                }
                            )?;
                            continue;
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
                        continue;
                    }
                    let req_id = _next_request_id(next_req_id)?;
                    state.pending_controls.insert(req_id.clone(), pending);
                    stream
                        .write_value(&protocol::control_request(&req_id, request_payload))
                        .await?;
                }
                SessionCommand::Rename { submission, title } => {
                    adapter_support::reject_rename(
                        events,
                        submission,
                        title,
                        "Claude Code does not support renaming conversations here."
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
                                    "Invalid Claude Code prompt submission."
                                ))
                            }
                        )?;
                        continue;
                    }
                    if stopping || !state.pending_prompts.is_empty() {
                        if state.pending_prompts.len() >= MAX_QUEUED_PROMPTS {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Steered {
                                    submission: queued,
                                    result: Err(io::Error::other(
                                        "Too many queued Claude Code messages."
                                    ))
                                }
                            )?;
                        } else {
                            state.pending_prompts.insert_ordered(queued, text);
                        }
                        continue;
                    }
                    let outgoing = protocol::user_message(&text, state.known_session_id.as_deref());
                    match stream.write_value(&outgoing).await {
                        Ok(()) => {
                            if let Some(sid) = state.known_session_id.clone() {
                                _publish_user_reconcile(
                                    events,
                                    &sid,
                                    queued,
                                    &turn_id,
                                    prompt_display
                                )?;
                            } else {
                                pending_reconciles.push_back((queued, prompt_display));
                            }
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Steered {
                                    submission: queued,
                                    result: Ok(())
                                }
                            )?;
                        }
                        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Steered {
                                    submission: queued,
                                    result: Err(io::Error::new(
                                        io::ErrorKind::InvalidInput,
                                        "Prompt or attachment exceeds Claude Code message limits."
                                    ))
                                }
                            )?;
                        }
                        Err(error) => return Err(error)
                    }
                }
                _ => {}
            },
            TurnWake::Reply(Some(decision)) => {
                if stopping {
                    continue;
                }
                let Some(pos) = pending_permissions
                    .iter()
                    .position(|id| id == &decision.request_id)
                else {
                    continue;
                };
                pending_permissions.remove(pos);
                let frame = approval::finish_decision(decision);
                stream.write_value(&frame).await?;
            }
            TurnWake::Reply(None) => {
                return Err(io::Error::other(
                    "Claude Code permission reply channel closed unexpectedly."
                ));
            }
            TurnWake::Frame(Err(error)) => return Err(error),
            TurnWake::Frame(Ok(frame)) => {
                let frame_sid = frame.get("session_id").and_then(Value::as_str);
                if let Some(expected_sid) = state.known_session_id.as_deref()
                    && frame_sid.is_some_and(|sid| sid != expected_sid)
                {
                    if frame.get("type").and_then(Value::as_str) == Some("control_request")
                        && let Some(request_id) = frame.get("request_id").and_then(Value::as_str)
                    {
                        stream
                            .write_value(&protocol::control_response_error(
                                request_id,
                                "Control request session does not match the active session."
                            ))
                            .await?;
                    }
                    continue;
                }
                if let Some(sid) = frame_sid {
                    _activate_session(state, events, sid)?;
                    if let Some(active_sid) = state.active_session_id().map(str::to_owned) {
                        while let Some((sub, text)) = pending_reconciles.pop_front() {
                            _publish_user_reconcile(events, &active_sid, sub, &turn_id, text)?;
                        }
                    }
                }
                match frame.get("type").and_then(Value::as_str) {
                    Some("system") => {
                        _handle_system_frame(state, events, &frame, true)?;
                    }
                    Some("stream_event") => {
                        if _is_sidechain(&frame) || state.active_session_id().is_none() {
                            continue;
                        }
                        _mark_resumable(state, events)?;
                        if let Some(event) = frame.get("event") {
                            let timestamp = crate::adapter_support::parse_timestamp(&frame)
                                .or_else(|| crate::adapter_support::parse_timestamp(event));
                            if let Some((message, append)) =
                                content.process_stream_event(event, Some(&turn_id), timestamp)
                                && let Some(session_id) = state.active_session_id()
                            {
                                adapter_support::publish_event(
                                    events,
                                    SessionEvent::Message {
                                        session: session_id.to_owned(),
                                        message,
                                        append
                                    }
                                )?;
                            }
                        }
                    }
                    Some("assistant") => {
                        if _is_sidechain(&frame) {
                            continue;
                        }
                        if frame.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true) {
                            if let Some(text) = _api_error_text(&frame) {
                                last_api_error = Some(text);
                            }
                            continue;
                        }
                        let Some(session_id) = state.active_session_id().map(str::to_owned) else {
                            continue;
                        };
                        _mark_resumable(state, events)?;
                        for (message, append) in content.process_assistant(&frame, Some(&turn_id)) {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Message {
                                    session: session_id.clone(),
                                    message,
                                    append
                                }
                            )?;
                        }
                    }
                    Some("user") => {
                        if _is_sidechain(&frame) {
                            continue;
                        }
                        let Some(session_id) = state.active_session_id().map(str::to_owned) else {
                            continue;
                        };
                        let fallback = frame
                            .get("uuid")
                            .and_then(Value::as_str)
                            .unwrap_or("claude-user");
                        let msgs = content.process_user(&frame, fallback, Some(&turn_id), false);
                        if !msgs.is_empty() {
                            _mark_resumable(state, events)?;
                        }
                        for (message, append) in msgs {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Message {
                                    session: session_id.clone(),
                                    message,
                                    append
                                }
                            )?;
                        }
                    }
                    Some("control_request") => {
                        let Some(request_id) = frame.get("request_id").and_then(Value::as_str)
                        else {
                            continue;
                        };
                        let Some(request) = frame.get("request") else {
                            continue;
                        };
                        if pending_permissions.len() >= 8
                            || pending_permissions
                                .iter()
                                .any(|existing| existing == request_id)
                        {
                            stream
                                .write_value(&protocol::control_response_error(
                                    request_id,
                                    "Too many concurrent permission requests."
                                ))
                                .await?;
                            continue;
                        }
                        let Some(session_id) = state.active_session_id().map(str::to_owned) else {
                            stream
                                .write_value(&protocol::control_response_error(
                                    request_id,
                                    "Session is not initialized yet."
                                ))
                                .await?;
                            continue;
                        };
                        if stopping
                            && request.get("subtype").and_then(Value::as_str)
                                == Some("can_use_tool")
                        {
                            stream
                                .write_value(&protocol::control_response_success(
                                    request_id,
                                    json!({
                                        "behavior": "deny",
                                        "message": "User interrupted the turn."
                                    })
                                ))
                                .await?;
                            continue;
                        }
                        _mark_resumable(state, events)?;
                        match approval::handle_control_request(
                            &session_id,
                            request_id,
                            request,
                            &replies_tx
                        ) {
                            ControlAction::AutoRespond(response) => {
                                stream.write_value(&response).await?;
                            }
                            ControlAction::PromptUser(event) => {
                                pending_permissions.push(request_id.into());
                                adapter_support::publish_event(events, event)?;
                            }
                        }
                    }
                    Some("control_cancel_request") => {
                        if let Some(request_id) = frame.get("request_id").and_then(Value::as_str) {
                            pending_permissions.retain(|id| id != request_id);
                            adapter_support::publish_event(
                                events,
                                SessionEvent::PermissionResolved {
                                    native_id: request_id.into()
                                }
                            )?;
                        }
                    }
                    Some("control_response") => {
                        _handle_control_response(
                            state,
                            events,
                            Some((
                                &mut interrupt_req_id,
                                &mut stopping,
                                &mut interrupt_deadline
                            )),
                            &frame
                        )?;
                    }
                    Some("result") => {
                        adapter_support::clear_permissions(
                            events,
                            &mut pending_permissions,
                            |native_id| native_id
                        )?;
                        let duration_ms = frame
                            .get("duration_ms")
                            .and_then(Value::as_u64)
                            .or_else(|| u64::try_from(started.elapsed().as_millis()).ok());
                        if let Some(session_id) = state.active_session_id().map(str::to_owned) {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::TurnTiming {
                                    session: session_id,
                                    turn_id: turn_id.clone(),
                                    duration_ms
                                }
                            )?;
                        }
                        let outcome =
                            _parse_turn_result(&frame, stopping, last_api_error.as_deref());
                        if outcome.is_ok() {
                            _mark_resumable(state, events)?;
                        } else if let Err(ref error) = outcome
                            && super::ClaudeAdapter::is_auth_error(&error.to_string())
                        {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Account(Ok(crate::ProviderAccount::SignInRequired))
                            )?;
                        }
                        if let Some(submission) = active_submission {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::Finished {
                                    submission,
                                    result: outcome
                                }
                            )?;
                        } else {
                            adapter_support::publish_event(
                                events,
                                SessionEvent::TurnFinished { result: outcome }
                            )?;
                        }
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
    }
}

async fn _control_exchange<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    stream: &mut NdjsonStream<R, W>,
    next_req_id: &mut u32,
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    request: Value,
    publish_init_events: bool
) -> io::Result<Value> {
    let request_id = _next_request_id(next_req_id)?;
    let frame = protocol::control_request(&request_id, request);
    let received = stream.received_bytes();
    race(
        async {
            stream.write_value(&frame).await?;
            for _ in 0..128 {
                let incoming = stream.next_value().await?;
                if stream.received_bytes().saturating_sub(received) > 8_388_608 {
                    return Err(io::Error::other(
                        "Claude Code control response exceeded byte budget."
                    ));
                }
                match incoming.get("type").and_then(Value::as_str) {
                    Some("system") => {
                        _handle_system_frame(state, events, &incoming, publish_init_events)?;
                    }
                    Some("control_response") => {
                        let Some(response) = incoming.get("response") else {
                            continue;
                        };
                        if response.get("request_id").and_then(Value::as_str)
                            != Some(request_id.as_str())
                        {
                            _handle_control_response(state, events, None, &incoming)?;
                            continue;
                        }
                        return match response.get("subtype").and_then(Value::as_str) {
                            Some("success") => Ok(response
                                .get("response")
                                .cloned()
                                .unwrap_or_else(|| json!({}))),
                            Some("error") => Err(io::Error::other(ClaudeControlError(
                                response
                                    .get("error")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Claude Code control request failed.")
                                    .to_owned()
                            ))),
                            _ => Err(io::Error::other("Invalid Claude Code control response."))
                        };
                    }
                    Some("control_request") => {
                        if let Some(id) = incoming.get("request_id").and_then(Value::as_str) {
                            let message = if publish_init_events {
                                "Host cannot authorize requests during configuration."
                            } else {
                                "Host cannot authorize requests during setup."
                            };
                            let err = protocol::control_response_error(id, message);
                            stream.write_value(&err).await?;
                        }
                    }
                    Some("stream_event" | "assistant" | "user" | "result")
                        if publish_init_events && !_is_sidechain(&incoming) =>
                    {
                        state.buffered_frames.push_back(incoming);
                    }
                    _ => {}
                }
            }
            Err(io::Error::other(
                "Claude Code control response exceeded frame budget."
            ))
        },
        async {
            async_io::Timer::after(CONTROL_TIMEOUT).await;
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Claude Code control request timed out."
            ))
        }
    )
    .await
}

async fn _handle_idle_frame<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    stream: &mut NdjsonStream<R, W>,
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    frame: &Value
) -> io::Result<()> {
    match frame.get("type").and_then(Value::as_str) {
        Some("system") => _handle_system_frame(state, events, frame, true),
        Some("control_response") => _handle_control_response(state, events, None, frame),
        Some("control_request") => {
            if let Some(request_id) = frame.get("request_id").and_then(Value::as_str) {
                let err = protocol::control_response_error(
                    request_id,
                    "No active turn for tool approval."
                );
                stream.write_value(&err).await?;
            }
            Ok(())
        }
        _ => Ok(())
    }
}

fn _build_config_request(
    state: &ClaudeState,
    config: &str,
    value: &str
) -> Result<(Value, PendingControl), &'static str> {
    match config {
        "model" => {
            if !state.model_specs.iter().any(|c| c.value == value) {
                return Err("Model choice is unavailable.");
            }
            Ok((
                json!({"subtype": "set_model", "model": value}),
                PendingControl::Model(value.to_owned())
            ))
        }
        "effort" => {
            let Some(spec) = state.active_model_spec() else {
                return Err("Reasoning effort is unavailable.");
            };
            if !spec.supports_effort || !spec.supported_efforts.iter().any(|lvl| lvl == value) {
                return Err("Reasoning effort choice is unavailable.");
            }
            Ok((
                json!({
                    "subtype": "apply_flag_settings",
                    "settings": {"effortLevel": value}
                }),
                PendingControl::Effort(value.to_owned())
            ))
        }
        _ => Err("Configuration choice is unavailable.")
    }
}

fn _commit_control(state: &mut ClaudeState, control: PendingControl) {
    match control {
        PendingControl::Model(value) => {
            state.current_model = Some(value);
            state.refresh_effort_for_model();
        }
        PendingControl::Effort(value) => {
            state.committed_effort = Some(value);
            state.refresh_effort_for_model();
        }
        PendingControl::Mode(mode) => {
            state.modes.current_mode_id = mode;
        }
    }
}

fn _build_mode_request(
    state: &ClaudeState,
    mode: &str
) -> Result<(Value, PendingControl), &'static str> {
    if !state
        .modes
        .available_modes
        .iter()
        .any(|candidate| candidate.id == mode)
    {
        return Err("Execution mode is unavailable.");
    }
    Ok((
        json!({"subtype": "set_permission_mode", "mode": mode}),
        PendingControl::Mode(mode.to_owned())
    ))
}

async fn _apply_idle_control<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    stream: &mut NdjsonStream<R, W>,
    next_req_id: &mut u32,
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    built: Result<(Value, PendingControl), &'static str>
) -> io::Result<()> {
    let (request_payload, pending) = match built {
        Ok(built) => built,
        Err(error) => {
            return adapter_support::publish_event(
                events,
                SessionEvent::Failed {
                    operation: "configure",
                    error: error.into()
                }
            );
        }
    };
    match _control_exchange(stream, next_req_id, state, events, request_payload, true).await {
        Ok(_) => {
            _commit_control(state, pending);
            _publish_config(state, events)
        }
        Err(error) => {
            adapter_support::publish_event(
                events,
                SessionEvent::Failed {
                    operation: "configure",
                    error: error.to_string()
                }
            )?;
            if error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<ClaudeControlError>())
                .is_some()
            {
                Ok(())
            } else {
                Err(error)
            }
        }
    }
}

fn _handle_control_response(
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    mut turn_interrupt: Option<(&mut Option<String>, &mut bool, &mut Option<Instant>)>,
    frame: &Value
) -> io::Result<()> {
    let Some(response) = frame.get("response") else {
        return Ok(());
    };
    let req_id = response
        .get("request_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let matched_interrupt = turn_interrupt.as_mut().is_some_and(|(id, _, _)| {
        if id.as_deref() == Some(req_id) && !req_id.is_empty() {
            **id = None;
            true
        } else {
            false
        }
    });
    let matched = (!matched_interrupt)
        .then(|| state.pending_controls.remove(req_id))
        .flatten();
    let subtype = response.get("subtype").and_then(Value::as_str);
    if subtype == Some("success") {
        if let Some(control) = matched {
            _commit_control(state, control);
            _publish_config(state, events)?;
        }
        return Ok(());
    }
    if !matched_interrupt && matched.is_none() {
        return Ok(());
    }
    let operation = if matched_interrupt {
        if let Some((_, stopping, deadline)) = turn_interrupt {
            *stopping = false;
            *deadline = None;
        }
        "stop"
    } else {
        "configure"
    };
    let error = response
        .get("error")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("Claude Code control request failed.");
    adapter_support::publish_event(
        events,
        SessionEvent::Failed {
            operation,
            error: error.into()
        }
    )
}

fn _handle_system_frame(
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    frame: &Value,
    publish_events: bool
) -> io::Result<()> {
    if frame.get("subtype").and_then(Value::as_str) != Some("init") {
        return Ok(());
    }
    let commands = protocol::parse_commands(frame);
    if !commands.is_empty() {
        let changed = _merge_commands(&mut state.native_commands, commands);
        if publish_events && changed {
            adapter_support::publish_event(
                events,
                SessionEvent::Commands(state.native_commands.clone())
            )?;
        }
    }
    if let Some(session_id) = frame.get("session_id").and_then(Value::as_str) {
        if !protocol::is_valid_session_id(session_id) {
            return Err(io::Error::other(
                "Claude Code returned an invalid session identifier."
            ));
        }
        if state.known_session_id.is_none() {
            state.known_session_id = Some(session_id.into());
        }
    }
    let mut changed = false;
    if let Some(mode) = frame.get("permissionMode").and_then(Value::as_str) {
        if !publish_events && state.model_specs.is_empty() {
            state.pending_init_mode = Some(mode.into());
        } else if state.modes.current_mode_id != mode
            && state.modes.available_modes.iter().any(|c| c.id == mode)
        {
            state.modes.current_mode_id = mode.into();
            changed = true;
        }
    }
    if let Some(model) = frame.get("model").and_then(Value::as_str) {
        if !publish_events && state.model_specs.is_empty() {
            state.pending_init_model = Some(model.into());
        } else if let Some(resolved) = state.resolve_model_value(model)
            && state.current_model.as_deref() != Some(resolved.as_str())
        {
            state.current_model = Some(resolved);
            state.refresh_effort_for_model();
            changed = true;
        }
    }
    if publish_events && changed {
        _publish_config(state, events)?;
    }
    Ok(())
}

fn _merge_commands(existing: &mut Vec<String>, incoming: Vec<String>) -> bool {
    let mut changed = false;
    for command in incoming {
        let head = command.trim_end();
        if let Some(pos) = existing.iter().position(|item| item.trim_end() == head) {
            if !existing[pos].ends_with(' ') && command.ends_with(' ') {
                existing[pos] = command;
                changed = true;
            }
        } else if existing.len() < protocol::MAX_COMMANDS {
            existing.push(command);
            changed = true;
        }
    }
    changed
}

fn _activate_session(
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    session_id: &str
) -> io::Result<()> {
    if !protocol::is_valid_session_id(session_id) {
        return Err(io::Error::other(
            "Claude Code returned an invalid session identifier."
        ));
    }
    if !state.activated {
        if state.known_session_id.is_none() {
            state.known_session_id = Some(session_id.into());
        }
        let effective_id = state.known_session_id.as_deref().unwrap_or(session_id);
        state.activated = true;
        let snapshot = state.snapshot(effective_id);
        adapter_support::publish_event(
            events,
            SessionEvent::Created(
                Box::new(snapshot),
                state.directory.clone(),
                state.metadata()
            )
        )?;
    }
    Ok(())
}

fn _mark_resumable(
    state: &mut ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    if !state.resumable_published
        && let Some(session_id) = state.active_session_id().map(str::to_owned)
    {
        state.resumable_published = true;
        adapter_support::publish_event(
            events,
            SessionEvent::Resumable {
                locator: SessionLocator {
                    session_id,
                    directory: state.directory.clone()
                }
            }
        )?;
    }
    Ok(())
}

fn _publish_user_reconcile(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    session_id: &str,
    submission: u32,
    turn_id: &str,
    text: String
) -> io::Result<()> {
    let mut message = ProviderMessage::new(
        format!("claude-user-{submission}"),
        ConversationMessageRole::User,
        text
    );
    message.turn_id = Some(turn_id.to_owned());
    adapter_support::publish_event(
        events,
        SessionEvent::Message {
            session: session_id.into(),
            message,
            append: false
        }
    )
}

fn _publish_config(
    state: &ClaudeState,
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    if let Some(session_id) = state.active_session_id() {
        adapter_support::publish_event(
            events,
            SessionEvent::Configured {
                session: session_id.to_owned(),
                config: state.controls(),
                modes: Some(state.modes.clone()),
                metadata: state.metadata(),
                pending: false
            }
        )
    } else {
        adapter_support::publish_event(
            events,
            SessionEvent::DraftConfigured {
                config: state.controls(),
                modes: Some(state.modes.clone()),
                metadata: state.metadata()
            }
        )
    }
}

fn _api_error_text(frame: &Value) -> Option<String> {
    frame
        .pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(str::to_owned)
}

fn _parse_turn_result(
    frame: &Value,
    stopping: bool,
    fallback_error: Option<&str>
) -> io::Result<ProviderTurnOutcome> {
    let is_error = frame.get("is_error").and_then(Value::as_bool) == Some(true);
    let subtype = frame.get("subtype").and_then(Value::as_str);
    if subtype == Some("interrupted") || stopping {
        return Ok(ProviderTurnOutcome::Cancelled);
    }
    if is_error {
        let error = frame
            .get("result")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .or_else(|| {
                frame
                    .get("errors")
                    .and_then(Value::as_array)
                    .and_then(|errors| {
                        errors
                            .iter()
                            .filter_map(Value::as_str)
                            .find(|text| !text.trim().is_empty())
                    })
            })
            .or_else(|| fallback_error.filter(|text| !text.trim().is_empty()))
            .unwrap_or("Claude Code turn failed.");
        return Err(io::Error::other(error));
    }
    Ok(ProviderTurnOutcome::Completed)
}

fn _is_sidechain(frame: &Value) -> bool {
    frame
        .get("parent_tool_use_id")
        .is_some_and(|value| !value.is_null())
        || frame.get("isSidechain").and_then(Value::as_bool) == Some(true)
}

fn _next_request_id(counter: &mut u32) -> io::Result<String> {
    *counter = counter
        .checked_add(1)
        .ok_or_else(|| io::Error::other("Claude Code request ID space exhausted."))?;
    Ok(format!("nanika-{}", *counter))
}

#[cfg(test)]
#[path = "../../tests/claude/session.rs"]
mod tests;
