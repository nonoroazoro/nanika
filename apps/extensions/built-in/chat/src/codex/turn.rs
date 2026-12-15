use super::{
    CodexConnection, CodexMessage, CodexRpcError, codex_session::CodexSession, session::next_id,
    turn_input::TurnInput, updates
};
use crate::session::{SessionCommand, SessionEvent};
use futures_channel::mpsc::{self, Receiver};
use futures_lite::{
    StreamExt,
    future::race,
    io::{AsyncRead, AsyncWrite}
};
use nanika_extension_chat::ProviderTurnOutcome;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    time::{Duration, Instant}
};

pub(super) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    commands: &mut Receiver<SessionCommand>,
    selected: &mut CodexSession,
    submission: u32,
    text: crate::ProviderPrompt,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>
) -> io::Result<()> {
    if !_valid_prompt(submission, &text) {
        updates::publish(
            events,
            SessionEvent::Rejected {
                submission,
                reason: "Invalid Codex prompt submission."
            }
        )?;
        return Ok(());
    }
    let mut overrides = super::codex_settings::MidTurnOverrides::default();
    let mut renames: BTreeMap<u32, (u32, String, Instant)> = BTreeMap::new();
    let start = next_id(request)?;
    connection
        .request(
            start,
            "turn/start",
            selected
                .settings
                .turn_params(&selected.locator.session_id, text)
        )
        .await?;
    let start_deadline = Instant::now() + Duration::from_secs(30);
    let mut steering: BTreeMap<u32, (u32, crate::ProviderPrompt, Instant)> = BTreeMap::new();
    let mut pending_steers: VecDeque<(u32, crate::ProviderPrompt)> = VecDeque::new();
    let mut acknowledged = false;
    let mut turn: Option<String> = None;
    let mut started_at = None;
    let mut completed = None;
    let mut stopping = false;
    let mut interrupt_sent = false;
    let mut interrupt = None;
    let mut interrupt_deadline = None;
    let mut streamed: BTreeMap<String, usize> = BTreeMap::new();
    let mut file_changes: BTreeMap<String, Value> = BTreeMap::new();
    let mut permissions: BTreeMap<String, (Value, super::approval_choices::ApprovalChoices)> =
        BTreeMap::new();
    let (replies, mut responses) = mpsc::channel(8);
    loop {
        if completed.is_some() {
            while let Some((item_sub, item_text)) = pending_steers.pop_front() {
                if stopping {
                    updates::publish(
                        events,
                        SessionEvent::Finished {
                            submission: item_sub,
                            result: Ok(ProviderTurnOutcome::Cancelled)
                        }
                    )?;
                } else {
                    selected.pending_prompts.insert_ordered(item_sub, item_text);
                }
            }
        }
        if acknowledged
            && steering.is_empty()
            && pending_steers.is_empty()
            && renames.is_empty()
            && interrupt.is_none()
            && let Some(result) = completed.take()
        {
            // Completion is authoritative even when no settings notification arrived.
            // Retain unconfirmed selection intent; never resume the thread as a repair step.
            overrides.commit(&mut selected.settings, &selected.locator.session_id, events)?;
            updates::publish(events, SessionEvent::Finished { submission, result })?;
            return Ok(());
        }
        let deadline = if !acknowledged {
            Some(start_deadline)
        } else {
            interrupt_deadline
        };
        let deadline = deadline
            .into_iter()
            .chain(steering.values().map(|(_, _, deadline)| *deadline))
            .chain(renames.values().map(|(_, _, deadline)| *deadline))
            .min();
        let input = race(
            race(async { TurnInput::Wire(connection.next().await) }, async {
                TurnInput::Command(commands.next().await)
            }),
            race(
                async { TurnInput::Permission(responses.next().await) },
                async {
                    match deadline {
                        Some(deadline) => {
                            async_io::Timer::at(deadline).await;
                            TurnInput::Timeout
                        }
                        None => std::future::pending().await
                    }
                }
            )
        )
        .await;
        match input {
            TurnInput::Timeout => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Codex did not confirm the turn operation. Reconnect without resending the prompt."
                ));
            }
            TurnInput::Command(None) => return Ok(()),
            TurnInput::Command(Some(SessionCommand::Stop)) => {
                selected.pending_prompts.drain_cancelled(events)?;
                if !stopping {
                    stopping = true;
                    while let Some((cancelled, _)) = pending_steers.pop_front() {
                        updates::publish(
                            events,
                            SessionEvent::Finished {
                                submission: cancelled,
                                result: Ok(ProviderTurnOutcome::Cancelled)
                            }
                        )?;
                    }
                    for (native_id, (id, options)) in std::mem::take(&mut permissions) {
                        let cancelled = options.resolve(Ok(
                            nanika_extension_chat::ProviderPermissionDecision::Cancelled
                        ));
                        connection.respond(id, cancelled).await?;
                        updates::publish(events, SessionEvent::PermissionResolved { native_id })?;
                    }
                }
            }
            TurnInput::Command(Some(SessionCommand::Prompt { submission, text })) => {
                if !_valid_prompt(submission, &text) {
                    updates::publish(
                        events,
                        SessionEvent::Steered {
                            submission,
                            result: Err(io::Error::other("Invalid Codex prompt submission."))
                        }
                    )?;
                    continue;
                }
                if steering.len() + pending_steers.len() + selected.pending_prompts.len() >= 8 {
                    updates::publish(
                        events,
                        SessionEvent::Steered {
                            submission,
                            result: Err(io::Error::other("Too many unacknowledged CLI requests."))
                        }
                    )?;
                    continue;
                }
                if completed.is_some() || stopping || !selected.pending_prompts.is_empty() {
                    selected.pending_prompts.insert_ordered(submission, text);
                    continue;
                }
                if let Some(expected_turn_id) = turn.as_deref() {
                    _send_steer(
                        connection,
                        request,
                        &selected.locator.session_id,
                        expected_turn_id,
                        submission,
                        text,
                        &mut steering
                    )
                    .await?;
                } else {
                    pending_steers.push_back((submission, text));
                }
            }
            TurnInput::Command(Some(
                command @ (SessionCommand::SetConfig { .. } | SessionCommand::SetMode { .. })
            )) => match overrides.apply_command(&selected.settings, command) {
                Ok(preview) => {
                    updates::publish(events, preview.event(&selected.locator.session_id)?)?;
                }
                Err(error) => updates::publish(
                    events,
                    SessionEvent::Failed {
                        operation: "configure",
                        error
                    }
                )?
            },
            TurnInput::Command(Some(SessionCommand::Rename { submission, title })) => {
                let id = next_id(request)?;
                connection
                    .request(
                        id,
                        "thread/name/set",
                        json!({
                            "threadId": selected.locator.session_id, "name": title
                        })
                    )
                    .await?;
                renames.insert(
                    id,
                    (submission, title, Instant::now() + Duration::from_secs(30))
                );
            }
            TurnInput::Command(Some(_)) => updates::publish(
                events,
                SessionEvent::Failed {
                    operation: "change",
                    error: "Conversation changes are unavailable during an active turn.".into()
                }
            )?,
            TurnInput::Permission(None) => {
                return Err(io::Error::other("Permission response queue disconnected."));
            }
            TurnInput::Permission(Some((id, response))) => {
                if stopping {
                    continue;
                }
                let key = serde_json::to_string(&id)?;
                if let Some((_, options)) = permissions.remove(&key) {
                    let result = options.resolve(response);
                    connection.respond(id, result).await?;
                }
            }
            TurnInput::Wire(Err(error)) => return Err(error),
            TurnInput::Wire(Ok(CodexMessage::Response { id, result })) => {
                if let Some((submission, title, _)) = id
                    .as_u64()
                    .and_then(|id| u32::try_from(id).ok())
                    .and_then(|id| renames.remove(&id))
                {
                    updates::publish(
                        events,
                        SessionEvent::Renamed {
                            submission,
                            title,
                            result: result.map(|_| ()).map_err(io::Error::other)
                        }
                    )?;
                } else if let Some((submission, prompt, _)) = id
                    .as_u64()
                    .and_then(|id| u32::try_from(id).ok())
                    .and_then(|id| steering.remove(&id))
                {
                    match result {
                        Ok(_) => updates::publish(
                            events,
                            SessionEvent::Steered {
                                submission,
                                result: Ok(())
                            }
                        )?,
                        Err(error)
                            if stopping
                                && (completed.is_some() || _is_turn_ended_steer_error(&error)) =>
                        {
                            updates::publish(
                                events,
                                SessionEvent::Finished {
                                    submission,
                                    result: Ok(ProviderTurnOutcome::Cancelled)
                                }
                            )?;
                        }
                        Err(error)
                            if !stopping
                                && (completed.is_some() || _is_turn_ended_steer_error(&error)) =>
                        {
                            selected.pending_prompts.insert_ordered(submission, prompt);
                        }
                        Err(error) => updates::publish(
                            events,
                            SessionEvent::Steered {
                                submission,
                                result: Err(io::Error::other(error))
                            }
                        )?
                    }
                } else if id.as_u64() == Some(u64::from(start)) && !acknowledged {
                    acknowledged = true;
                    match result {
                        Ok(result) => {
                            let native = result.get("turn").ok_or_else(|| {
                                io::Error::other("Codex returned no admitted turn.")
                            })?;
                            _bind_turn(&mut turn, updates::identifier(native, "id")?)?;
                            if let Some(ts) = native.get("startedAt").and_then(Value::as_i64) {
                                started_at = Some(ts);
                            }
                            updates::publish(
                                events,
                                SessionEvent::Resumable {
                                    locator: selected.locator.clone()
                                }
                            )?;
                            if native.get("status").and_then(Value::as_str) != Some("inProgress") {
                                completed = Some(_finish(native)?);
                            } else if !stopping && let Some(expected_turn_id) = turn.as_deref() {
                                while let Some((steer_submission, steer_text)) =
                                    pending_steers.pop_front()
                                {
                                    _send_steer(
                                        connection,
                                        request,
                                        &selected.locator.session_id,
                                        expected_turn_id,
                                        steer_submission,
                                        steer_text,
                                        &mut steering
                                    )
                                    .await?;
                                }
                            }
                        }
                        Err(error) => completed = Some(Err(io::Error::other(error)))
                    }
                } else if id.as_u64() == interrupt.map(u64::from) {
                    interrupt = None;
                    interrupt_deadline = None;
                    if let Err(error) = result {
                        stopping = false;
                        interrupt_sent = false;
                        updates::publish(
                            events,
                            SessionEvent::Failed {
                                operation: "stop",
                                error: error.to_string()
                            }
                        )?;
                    }
                } else {
                    return Err(io::Error::other("Unexpected active-turn response ID."));
                }
            }
            TurnInput::Wire(Ok(CodexMessage::Request {
                id,
                method,
                mut params
            })) => {
                let same_thread = params.get("threadId").and_then(Value::as_str)
                    == Some(&selected.locator.session_id);
                let native_turn = params.get("turnId").and_then(Value::as_str);
                if !same_thread
                    || native_turn.is_none()
                    || turn
                        .as_deref()
                        .is_some_and(|current| Some(current) != native_turn)
                    || completed.is_some()
                    || permissions.len() >= 8
                {
                    connection
                        .respond(
                            id,
                            Err(_native_error(
                                -32602,
                                "No matching active turn can authorize this request."
                            ))
                        )
                        .await?;
                    continue;
                }
                _bind_turn(&mut turn, native_turn.unwrap())?;
                let key = serde_json::to_string(&id)?;
                if permissions.contains_key(&key) {
                    return Err(io::Error::other("Duplicate native permission request ID."));
                }
                if method == "item/fileChange/requestApproval"
                    && let Some(changes) = params
                        .get("itemId")
                        .and_then(Value::as_str)
                        .and_then(|id| file_changes.get(id))
                {
                    params["fileChanges"] = changes.clone();
                }
                match super::approval::request(
                    &selected.locator.session_id,
                    &method,
                    params,
                    id.clone(),
                    replies.clone()
                ) {
                    Ok((request, responder, options)) => {
                        if stopping {
                            drop((request, responder));
                            let cancelled = options.resolve(Ok(
                                nanika_extension_chat::ProviderPermissionDecision::Cancelled
                            ));
                            connection.respond(id, cancelled).await?;
                            continue;
                        }
                        let description = options.description.clone();
                        let labels = options.labels.clone();
                        permissions.insert(key.clone(), (id, options));
                        updates::publish(
                            events,
                            SessionEvent::Permission {
                                description,
                                labels,
                                native_id: key.clone(),
                                request: Box::new(request),
                                responder
                            }
                        )?;
                    }
                    Err(error) => {
                        connection
                            .respond(id, Err(_native_error(-32601, &error.to_string())))
                            .await?;
                        updates::publish(
                            events,
                            SessionEvent::Failed {
                                operation: "permission",
                                error: error.to_string()
                            }
                        )?;
                    }
                }
            }
            TurnInput::Wire(Ok(CodexMessage::Notification { method, params })) => {
                if params.get("threadId").and_then(Value::as_str)
                    != Some(&selected.locator.session_id)
                {
                    continue;
                }
                if method == "thread/settings/updated" {
                    selected.notify(&method, &params, Some(&mut overrides), events)?;
                    continue;
                }
                if method == "serverRequest/resolved" {
                    let id = params.get("requestId").ok_or_else(|| {
                        io::Error::other("Resolved permission has no request ID.")
                    })?;
                    let key = serde_json::to_string(id)?;
                    if permissions.remove(&key).is_some() {
                        updates::publish(
                            events,
                            SessionEvent::PermissionResolved { native_id: key }
                        )?;
                    }
                    continue;
                }
                // Only recognized turn-scoped notifications may bind a turn.
                // Their native schemas require identity; missing IDs must not
                // turn an unscoped delta into text for the current conversation.
                let native_turn = match method.as_str() {
                    "item/agentMessage/delta" | "item/started" | "item/completed" => {
                        Some(updates::identifier(&params, "turnId")?)
                    }
                    "turn/started" | "turn/completed" => {
                        let native = params.get("turn").ok_or_else(|| {
                            io::Error::other("Native turn notification has no turn.")
                        })?;
                        Some(updates::identifier(native, "id")?)
                    }
                    _ => None
                };
                if let Some(native_turn) = native_turn {
                    if turn
                        .as_deref()
                        .is_some_and(|current| current != native_turn)
                    {
                        continue;
                    }
                    _bind_turn(&mut turn, native_turn)?;
                    if completed.is_none() && method != "turn/completed" && !stopping {
                        while let Some((steer_submission, steer_text)) = pending_steers.pop_front()
                        {
                            _send_steer(
                                connection,
                                request,
                                &selected.locator.session_id,
                                native_turn,
                                steer_submission,
                                steer_text,
                                &mut steering
                            )
                            .await?;
                        }
                    }
                }
                if method == "turn/started"
                    && let Some(ts) = params.pointer("/turn/startedAt").and_then(Value::as_i64)
                {
                    started_at = Some(ts);
                }
                match method.as_str() {
                    "item/agentMessage/delta" if completed.is_none() => {
                        let item = updates::identifier(&params, "itemId")?;
                        let delta = updates::string(&params, "delta")?;
                        if streamed.len() >= 1024 && !streamed.contains_key(item) {
                            return Err(io::Error::other(
                                "Native turn exceeded its streaming item limit."
                            ));
                        }
                        let count = streamed.entry(item.into()).or_default();
                        *count = count
                            .checked_add(delta.len())
                            .ok_or_else(|| io::Error::other("Native text length overflow."))?;
                        updates::text(events, &selected.locator.session_id, item, delta)?;
                    }
                    "item/started" | "item/completed" if completed.is_none() => {
                        let item = params.get("item").ok_or_else(|| {
                            io::Error::other("Native item notification has no item.")
                        })?;
                        let done = method == "item/completed";
                        if item.get("type").and_then(Value::as_str) == Some("fileChange") {
                            let id = updates::identifier(item, "id")?;
                            if done {
                                file_changes.remove(id);
                            } else {
                                if file_changes.len() >= 8 && !file_changes.contains_key(id) {
                                    return Err(io::Error::other(
                                        "Too many pending native file change contexts."
                                    ));
                                }
                                file_changes
                                    .insert(id.into(), super::approval::file_changes(item)?);
                            }
                        }
                        if done {
                            streamed.remove(updates::identifier(item, "id")?);
                            let mut message = super::content::decode(item)?;
                            message.turn_id = turn.clone();
                            message.timestamp = message
                                .timestamp
                                .or_else(|| super::content::timestamp(&params))
                                .or(started_at
                                    .filter(|value| (0..=253_402_300_799).contains(value)));
                            updates::publish(
                                events,
                                SessionEvent::Message {
                                    session: selected.locator.session_id.clone(),
                                    message,
                                    append: false
                                }
                            )?;
                        } else if item.get("type").and_then(Value::as_str) != Some("userMessage") {
                            let mut message = super::content::decode(item)?;
                            message.turn_id = turn.clone();
                            message.timestamp = message
                                .timestamp
                                .or_else(|| super::content::timestamp(&params))
                                .or(started_at
                                    .filter(|value| (0..=253_402_300_799).contains(value)));
                            updates::publish(
                                events,
                                SessionEvent::Message {
                                    session: selected.locator.session_id.clone(),
                                    message,
                                    append: false
                                }
                            )?;
                        }
                    }
                    "turn/completed" => {
                        let native = params
                            .get("turn")
                            .ok_or_else(|| io::Error::other("Native completion has no turn."))?;
                        updates::publish(
                            events,
                            SessionEvent::TurnTiming {
                                session: selected.locator.session_id.clone(),
                                turn_id: updates::identifier(native, "id")?.to_owned(),
                                duration_ms: super::timing::duration(native)
                            }
                        )?;
                        completed =
                            Some(_finish(params.get("turn").ok_or_else(|| {
                                io::Error::other("Native completion has no turn.")
                            })?)?)
                    }
                    "thread/name/updated" => {
                        if let Some(name) = params.get("threadName").and_then(Value::as_str) {
                            updates::title(events, &selected.locator.session_id, name)?;
                        }
                    }
                    _ => {}
                }
            }
        }
        if stopping
            && !interrupt_sent
            && completed.is_none()
            && let Some(turn) = &turn
        {
            let id = next_id(request)?;
            connection
                .request(
                    id,
                    "turn/interrupt",
                    json!({"threadId": selected.locator.session_id, "turnId": turn})
                )
                .await?;
            interrupt = Some(id);
            interrupt_sent = true;
            interrupt_deadline = Some(Instant::now() + Duration::from_secs(30));
        }
    }
}

fn _native_error(code: i64, message: &str) -> CodexRpcError {
    CodexRpcError {
        code,
        message: message.into(),
        data: None
    }
}

fn _valid_prompt(submission: u32, text: &crate::ProviderPrompt) -> bool {
    submission != 0
        && !text.parts.is_empty()
        && !(text.text().trim().is_empty()
            && text
                .parts
                .iter()
                .all(|part| matches!(part, nanika_protocol::ConversationPromptPart::Text { .. })))
        && text.text().chars().count() <= 32_768
}

fn _is_turn_ended_steer_error(error: &CodexRpcError) -> bool {
    let text = error.to_string().to_ascii_lowercase();
    text.contains("expectedturnid")
        || text.contains("no active turn")
        || text.contains("not in progress")
        || text.contains("turn already")
        || text.contains("turn is not active")
        || text.contains("turn completed")
        || text.contains("turn ended")
        || text.contains("interrupted")
        || text.contains("cancelled")
        || text.contains("canceled")
}

async fn _send_steer<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    session_id: &str,
    expected_turn_id: &str,
    submission: u32,
    text: crate::ProviderPrompt,
    steering: &mut BTreeMap<u32, (u32, crate::ProviderPrompt, Instant)>
) -> io::Result<()> {
    let id = next_id(request)?;
    connection
        .request(
            id,
            "turn/steer",
            json!({
                "threadId": session_id,
                "expectedTurnId": expected_turn_id,
                "input": super::prompt::input(&text)
            })
        )
        .await?;
    steering.insert(
        id,
        (submission, text, Instant::now() + Duration::from_secs(30))
    );
    Ok(())
}

fn _bind_turn(current: &mut Option<String>, id: &str) -> io::Result<()> {
    if id.is_empty()
        || id.len() > 128
        || id.chars().any(char::is_control)
        || current.as_deref().is_some_and(|current| current != id)
    {
        return Err(io::Error::other("Conflicting native turn identity."));
    }
    *current = Some(id.into());
    Ok(())
}

fn _finish(turn: &Value) -> io::Result<io::Result<ProviderTurnOutcome>> {
    Ok(match updates::string(turn, "status")? {
        "completed" => Ok(ProviderTurnOutcome::Completed),
        "interrupted" => Ok(ProviderTurnOutcome::Cancelled),
        "failed" => Err(io::Error::other(
            turn.get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("Native Codex turn failed.")
                .to_owned()
        )),
        _ => return Err(io::Error::other("Native turn has no terminal status."))
    })
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../../tests/codex/turn.rs"]
mod tests;
