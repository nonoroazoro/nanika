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
    mut directory: PathBuf,
    initial: Option<SessionLocator>,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> std::io::Result<()>
) -> io::Result<()> {
    let mut connection = CodexConnection::new(reader, writer, 1_048_576.try_into().unwrap());
    let mut request = 0;
    exchange(&mut connection, &mut request, "initialize", json!({
        "clientInfo": {"name": "nanika", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {}
    })).await?;
    connection.notify("initialized").await?;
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
    let mut selected = None;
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
        let incoming = futures_lite::future::race(async { Ok(connection.next().await) }, async {
            Err(commands.next().await)
        })
        .await;
        let command = match incoming {
            Ok(Ok(CodexMessage::Notification { method, params })) => {
                if let Some(session) = selected.as_mut() {
                    session.notify(&method, &params, None, None, &events)?;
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
        };
        // Native identity is an internal dependency of both sending and renaming.
        // Creating it must never require the user to submit a throwaway message first.
        if selected.is_none()
            && (matches!(
                &command,
                SessionCommand::Prompt { .. }
                    | SessionCommand::Rename { .. }
                    | SessionCommand::SetMode { .. }
            ) || draft.is_none() && matches!(&command, SessionCommand::SetModel { .. }))
        {
            match _select_model(
                &mut connection,
                &mut request,
                &events,
                pending_restore.clone(),
                directory.clone(),
                draft
                    .as_ref()
                    .map(|draft: &super::codex_draft::CodexDraft| draft.model.as_str())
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
                            SessionCommand::SetMode { .. } | SessionCommand::SetModel { .. } => {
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
            SessionCommand::New {
                directory: next_directory
            } => {
                directory = next_directory;
                selected = None;
                pending_restore = None;
                updates::publish(
                    &events,
                    SessionEvent::Draft {
                        directory: directory.clone(),
                        reset: true
                    }
                )?;
                draft = _draft(&mut connection, &mut request, &events, &directory).await?;
            }
            SessionCommand::Load { session, directory } => {
                let locator = SessionLocator {
                    session_id: session.clone(),
                    directory: directory.clone()
                };
                match _select(
                    &mut connection,
                    &mut request,
                    &events,
                    Some(locator),
                    directory.clone()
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
                            SessionEvent::Loaded {
                                session,
                                directory: selected
                                    .as_ref()
                                    .map(|session| session.locator.directory.clone())
                                    .unwrap_or(directory.clone()),
                                metadata: Vec::new(),
                                result: Err(error)
                            }
                        )?;
                        if fatal {
                            return Err(io::Error::other(
                                "Native restore completion was not confirmed."
                            ));
                        }
                    }
                }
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
                    |method, params| selected.notify(method, params, None, None, &events)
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
            SessionCommand::History { cursor, query } => {
                let result = super::history::list(
                    &mut connection,
                    &mut request,
                    &query,
                    cursor,
                    |method, params| {
                        if let Some(session) = selected.as_mut() {
                            session.notify(method, params, None, None, &events)?;
                        }
                        Ok(())
                    }
                )
                .await;
                let fatal = result
                    .as_ref()
                    .err()
                    .is_some_and(|error| !_remote_error(error));
                updates::publish(&events, SessionEvent::History(result))?;
                if fatal {
                    return Err(io::Error::other(
                        "Native history request did not complete safely."
                    ));
                }
            }
            command @ (SessionCommand::SetModel { .. } | SessionCommand::SetMode { .. }) => {
                if let Some(selected) = selected.as_mut() {
                    _reconfigure(&events, selected, command)?;
                } else if let (Some(draft), SessionCommand::SetModel { config, value }) =
                    (&mut draft, &command)
                {
                    if config == "model" {
                        match draft.choose(value) {
                            Ok(()) => updates::publish(
                                &events,
                                SessionEvent::DraftConfigured {
                                    config: Some(draft.config()?)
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
    mut notify: impl FnMut(&str, &Value) -> io::Result<()>
) -> io::Result<Value> {
    let id = next_id(request)?;
    let received = connection.received_bytes();
    futures_lite::future::race(async {
        connection.request(id, method, params).await?;
        for _ in 0..128 {
            let message = connection.next().await?;
            if connection.received_bytes().saturating_sub(received) > 8_388_608 {
                return Err(io::Error::other("Native control response exceeded its byte budget."));
            }
            match message {
                CodexMessage::Response { id: response, result } if response.as_u64() == Some(u64::from(id)) => return result.map_err(io::Error::other),
                CodexMessage::Response { .. } => return Err(io::Error::other("Unexpected Codex response ID.")),
                CodexMessage::Notification { method, params } => notify(&method, &params)?,
                CodexMessage::Request { id, .. } => connection.respond(id, Err(CodexRpcError {
                    code: -32601, message: "This control operation cannot authorize server requests.".into(), data: None
                })).await?
            }
        }
        Err(io::Error::other("Native control response exceeded its frame budget."))
    }, async {
        async_io::Timer::after(Duration::from_secs(30)).await;
        Err(io::Error::new(io::ErrorKind::TimedOut, "Native operation completion was not confirmed. Reconnect to restore confirmed state."))
    }).await
}

pub(super) fn next_id(request: &mut u32) -> io::Result<u32> {
    *request = request
        .checked_add(1)
        .ok_or_else(|| io::Error::other("Codex request ID space exhausted."))?;
    Ok(*request)
}

fn _remote_error(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|error| error.is::<CodexRpcError>())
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
    model: Option<&str>
) -> io::Result<CodexSession> {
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
        let config = settings.config()?;
        let modes = settings.modes()?;
        let metadata = settings.metadata()?;
        Ok::<_, io::Error>((settings, config, modes, metadata))
    }
    .await;
    let (settings, config, modes, metadata) = match setup {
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
                        .model_config(config)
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
                        .model_config(config)
                        .modes(modes)
                ),
                locator.directory.clone(),
                metadata
            )
        )?;
    }
    Ok(CodexSession { locator, settings })
}

/// Stage next-message intent locally. Native turn/start owns the actual mutation.
pub(super) fn _reconfigure(
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    selected: &mut CodexSession,
    command: SessionCommand
) -> io::Result<()> {
    let (model, mode) = match &command {
        SessionCommand::SetModel { config, value } if config == "model" => {
            (Some(value.as_str()), None)
        }
        SessionCommand::SetMode { mode } => (None, Some(mode.as_str())),
        _ => (Some(""), None)
    };
    match selected.settings.stage(model, mode) {
        Ok(()) => updates::publish(
            events,
            selected.settings.event(&selected.locator.session_id)?
        ),
        Err(error) => updates::publish(
            events,
            SessionEvent::Failed {
                operation: "configure",
                error: error.to_string()
            }
        )
    }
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
                    config: Some(draft.config()?)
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
