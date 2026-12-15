use super::{
    CodexConnection, CodexMessage, CodexRpcError, codex_session::CodexSession,
    codex_settings::CodexSettings, updates
};
use crate::session::{SessionCommand, SessionEvent, SessionLocator};
use futures_channel::mpsc::Receiver;
use futures_lite::{
    StreamExt,
    io::{AsyncRead, AsyncWrite}
};
use nanika_extension_chat::ProviderSessionSnapshot;
use serde_json::{Value, json};
use std::{io, path::PathBuf, time::Duration};

/// Native Codex owns agent execution and history. This loop only admits UI commands and
/// maps native results into the existing bounded conversation presentation vocabulary.
pub async fn run_session<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    directory: PathBuf,
    initial: Option<SessionLocator>,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> std::io::Result<()>
) -> io::Result<()> {
    let mut connection = super::open_connection(reader, writer, 1_048_576.try_into().unwrap());
    let mut request = 0;
    exchange(&mut connection, &mut request, "initialize", json!({
        "clientInfo": {"name": "nanika", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {}
    })).await?;
    connection.notify("initialized", None).await?;
    let account = exchange(
        &mut connection,
        &mut request,
        "account/read",
        json!({"refreshToken": false})
    )
    .await
    .and_then(|value| super::account::account_info(&value));
    let fatal = account
        .as_ref()
        .err()
        .is_some_and(|error| !_remote_error(error));
    updates::publish(&events, SessionEvent::Account(account))?;
    if fatal {
        return Err(io::Error::other(
            "Native account request did not complete safely."
        ));
    }
    let mut pending_restore = initial;
    let mut selected: Option<CodexSession> = None;
    let mut draft = None;
    if pending_restore.is_none() {
        updates::publish(
            &events,
            SessionEvent::Draft {
                directory: directory.clone(),
                reset: false
            }
        )?;
        draft = _draft(&mut connection, &mut request, &events, &directory).await?;
    } else {
        match _select(
            &mut connection,
            &mut request,
            &events,
            pending_restore.clone(),
            directory.clone()
        )
        .await
        {
            Ok(session) => {
                selected = Some(session);
                pending_restore = None;
            }
            Err(error) if _remote_error(&error) => updates::publish(
                &events,
                SessionEvent::Failed {
                    operation: "restore",
                    error: error.to_string()
                }
            )?,
            Err(error) => return Err(error)
        }
    }
    loop {
        let command = if let Some((submission, text)) = selected
            .as_mut()
            .and_then(|session| session.pending_prompts.pop_front())
        {
            SessionCommand::Prompt { submission, text }
        } else {
            let incoming =
                futures_lite::future::race(async { Ok(connection.next().await) }, async {
                    Err(commands.next().await)
                })
                .await;
            match incoming {
                Ok(Ok(CodexMessage::Notification { method, params })) => {
                    if let Some(session) = selected.as_mut() {
                        session.notify(&method, &params, None, &events)?;
                    }
                    continue;
                }
                Ok(Ok(CodexMessage::Request { id, .. })) => {
                    connection
                        .respond(
                            id,
                            Err(CodexRpcError {
                                code: -32602,
                                message: "No active Nanika turn can authorize this request.".into(),
                                data: None
                            })
                        )
                        .await?;
                    continue;
                }
                Ok(Ok(CodexMessage::Response { .. })) => {
                    return Err(io::Error::other("Unsolicited Codex response."));
                }
                Ok(Err(error)) => return Err(error),
                Err(None) => return Ok(()),
                Err(Some(command)) => command
            }
        };
        // Native identity is an internal dependency of both sending and renaming.
        // Creating it must never require the user to submit a throwaway message first.
        if selected.is_none()
            && (matches!(
                &command,
                SessionCommand::Prompt { .. } | SessionCommand::Rename { .. }
            ) || draft.is_none()
                && matches!(
                    &command,
                    SessionCommand::SetConfig { .. } | SessionCommand::SetMode { .. }
                ))
        {
            match _select_model(
                &mut connection,
                &mut request,
                &events,
                pending_restore.clone(),
                directory.clone(),
                draft.as_ref()
            )
            .await
            {
                Ok(session) => {
                    selected = Some(session);
                    pending_restore = None;
                }
                Err(error) => {
                    let fatal = !_remote_error(&error);
                    updates::publish(
                        &events,
                        match &command {
                            SessionCommand::Prompt { submission, .. } => SessionEvent::Finished {
                                submission: *submission,
                                result: Err(error)
                            },
                            SessionCommand::Rename { submission, title } => SessionEvent::Renamed {
                                submission: *submission,
                                title: title.clone(),
                                result: Err(error)
                            },
                            SessionCommand::SetMode { .. } | SessionCommand::SetConfig { .. } => {
                                SessionEvent::Failed {
                                    operation: "configure",
                                    error: error.to_string()
                                }
                            }
                            _ => unreachable!(
                                "only native conversation operations initialize a session"
                            )
                        }
                    )?;
                    if fatal {
                        return Err(io::Error::other("Native session transport failed."));
                    }
                    continue;
                }
            }
        }
        match command {
            SessionCommand::Prompt { submission, text } => {
                super::turn::run(
                    &mut connection,
                    &mut request,
                    &mut commands,
                    selected.as_mut().unwrap(),
                    submission,
                    text,
                    &events
                )
                .await?;
            }
            SessionCommand::Stop => {}
            SessionCommand::New | SessionCommand::Load { .. } | SessionCommand::History { .. } => {
                return Err(io::Error::other(
                    "Navigation or history command sent to session transport."
                ));
            }
            SessionCommand::Rename { submission, title } => {
                let selected = selected
                    .as_mut()
                    .expect("native conversation initialized above");
                let result = exchange_observed(
                    &mut connection,
                    &mut request,
                    "thread/name/set",
                    json!({"threadId": selected.locator.session_id, "name": title}),
                    |method, params| selected.notify(method, params, None, &events)
                )
                .await
                .map(|_| ());
                let fatal = result
                    .as_ref()
                    .err()
                    .is_some_and(|error| !_remote_error(error));
                if result.is_ok() {
                    // Native rename persists even a thread with no turns. Keep that confirmed identity.
                    updates::publish(
                        &events,
                        SessionEvent::Resumable {
                            locator: selected.locator.clone()
                        }
                    )?;
                }
                updates::publish(
                    &events,
                    SessionEvent::Renamed {
                        submission,
                        title,
                        result
                    }
                )?;
                if fatal {
                    return Err(io::Error::other(
                        "Native rename completion was not confirmed."
                    ));
                }
            }
            command @ (SessionCommand::SetConfig { .. } | SessionCommand::SetMode { .. }) => {
                if let Some(selected) = selected.as_mut() {
                    selected.reconfigure(&events, command)?;
                } else if let Some(draft) = draft.as_mut() {
                    let result = match &command {
                        SessionCommand::SetConfig { config, value } => draft.choose(config, value),
                        SessionCommand::SetMode { mode } => draft.choose_mode(mode),
                        _ => unreachable!()
                    };
                    match result {
                        Ok(()) => updates::publish(
                            &events,
                            SessionEvent::DraftConfigured {
                                config: draft.controls()?,
                                modes: Some(draft.modes()),
                                metadata: Vec::new()
                            }
                        )?,
                        Err(error) => updates::publish(
                            &events,
                            SessionEvent::Failed {
                                operation: "configure",
                                error: error.to_string()
                            }
                        )?
                    }
                } else {
                    unreachable!(
                        "configuration has either a native session or a loaded model catalog"
                    );
                }
            }
        }
    }
}

pub(super) async fn exchange<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    method: &str,
    params: Value
) -> io::Result<Value> {
    exchange_observed(connection, request, method, params, |_, _| Ok(())).await
}

/// Control replies never suppress notifications owned by an established session.
pub(super) async fn exchange_observed<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    method: &str,
    params: Value,
    notify: impl FnMut(&str, &Value) -> io::Result<()>
) -> io::Result<Value> {
    connection
        .exchange(
            request,
            method,
            params,
            crate::jsonrpc::JsonRpcExchangeOptions {
                max_frames: 128,
                max_bytes: 8_388_608,
                timeout: Duration::from_secs(30),
                byte_budget_error: "Native control response exceeded its byte budget.",
                frame_budget_error: "Native control response exceeded its frame budget.",
                timeout_error:
                    "Native operation completion was not confirmed. Reconnect to restore confirmed state."
            },
            notify,
            |_, _| Err(io::Error::other("Unexpected Codex response ID."))
        )
        .await
}

pub(super) fn next_id(request: &mut u32) -> io::Result<u32> {
    crate::jsonrpc::next_id(request, "Codex")
}

fn _remote_error(error: &io::Error) -> bool {
    crate::jsonrpc::is_remote_error(error)
}

async fn _select<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    initial: Option<SessionLocator>,
    directory: PathBuf
) -> io::Result<CodexSession> {
    _select_model(connection, request, events, initial, directory, None).await
}

async fn _select_model<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    initial: Option<SessionLocator>,
    directory: PathBuf,
    draft: Option<&super::codex_draft::CodexDraft>
) -> io::Result<CodexSession> {
    let model = draft.map(|draft| draft.model.as_str());
    let restoring = initial.is_some();
    if let Some(locator) = &initial {
        locator.validate().map_err(io::Error::other)?;
        updates::publish(
            events,
            SessionEvent::Loading {
                session: locator.session_id.clone()
            }
        )?;
    } else if !directory.is_absolute() || !directory.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select an existing absolute conversation directory."
        ));
    }
    let (method, params) = match &initial {
        Some(locator) => (
            "thread/resume",
            json!({"threadId": locator.session_id, "excludeTurns": true})
        ),
        None => ("thread/start", json!({"cwd": directory, "model": model}))
    };
    let result = exchange(connection, request, method, params).await?;
    let thread = result
        .get("thread")
        .ok_or_else(|| io::Error::other("Codex returned no thread."))?;
    let locator = SessionLocator {
        session_id: updates::string(thread, "id")?.into(),
        directory: PathBuf::from(updates::string(&result, "cwd")?)
    };
    locator.validate().map_err(io::Error::other)?;
    if initial
        .as_ref()
        .is_some_and(|initial| initial.session_id != locator.session_id)
    {
        return Err(io::Error::other(
            "Codex restored a different native conversation."
        ));
    }
    let setup = async {
        let mut settings = CodexSettings::new(result.clone())?;
        settings.load_models(connection, request).await?;
        if let Some(draft) = draft {
            if let Some(mode) = draft.mode_overridden.then_some(draft.mode.as_str()) {
                settings.stage(None, None, Some(mode))?;
            }
            if let Some(effort) = draft
                .effort_overridden
                .then_some(draft.effort.as_deref())
                .flatten()
            {
                let _ = settings.stage(None, Some(effort), None);
            }
        }
        let controls = settings.controls()?;
        let modes = settings.modes()?;
        let metadata = settings.metadata()?;
        Ok::<_, io::Error>((settings, controls, modes, metadata))
    }
    .await;
    let (settings, controls, modes, metadata) = match setup {
        Ok(ready) => ready,
        Err(error) => {
            if !restoring {
                // thread/start already created a native identity. A failed
                // catalog/settings read must not discard it or admit a prompt.
                updates::publish(
                    events,
                    SessionEvent::CreationIncomplete {
                        locator,
                        error: error.to_string().chars().take(512).collect()
                    }
                )?;
            }
            return Err(error);
        }
    };
    if restoring {
        super::history::hydrate(connection, request, &result, events).await?;
        if let Some(name) = thread.get("name").and_then(Value::as_str) {
            updates::title(events, &locator.session_id, name)?;
        }
        updates::publish(
            events,
            SessionEvent::Loaded {
                session: locator.session_id.clone(),
                directory: locator.directory.clone(),
                metadata,
                result: Ok(Box::new(
                    ProviderSessionSnapshot::new(locator.session_id.clone())
                        .controls(controls)
                        .modes(modes)
                ))
            }
        )?;
    } else {
        updates::publish(
            events,
            SessionEvent::Created(
                Box::new(
                    ProviderSessionSnapshot::new(locator.session_id.clone())
                        .controls(controls)
                        .modes(modes)
                ),
                locator.directory.clone(),
                metadata
            )
        )?;
    }
    Ok(CodexSession {
        locator,
        settings,
        pending_prompts: crate::PendingPromptQueue::new()
    })
}

#[cfg(test)]
#[path = "../../tests/codex/session.rs"]
mod tests;

async fn _draft<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    directory: &std::path::Path
) -> io::Result<Option<super::codex_draft::CodexDraft>> {
    match super::codex_draft::CodexDraft::load(connection, request, directory).await {
        Ok(draft) => {
            updates::publish(
                events,
                SessionEvent::DraftConfigured {
                    config: draft.controls()?,
                    modes: Some(draft.modes()),
                    metadata: Vec::new()
                }
            )?;
            Ok(Some(draft))
        }
        Err(error) => {
            updates::publish(
                events,
                SessionEvent::Failed {
                    operation: "models",
                    error: error.to_string()
                }
            )?;
            if _remote_error(&error) {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}
