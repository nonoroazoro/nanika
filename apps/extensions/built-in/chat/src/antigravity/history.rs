use super::acp::{self, AcpConnection, AcpRpcError};
use crate::{
    ProviderHistoryEntry, ProviderHistoryPage, adapter_support,
    session::{SessionCommand, SessionEvent}
};
use futures_channel::mpsc::Receiver;
use futures_lite::{
    StreamExt,
    future::race,
    io::{AsyncRead, AsyncWrite}
};
use serde_json::{Value, json};
use std::{collections::HashSet, io, path::PathBuf};

const PAGE_SIZE: usize = 30;
const MAX_RETURNED_SESSIONS: usize = 256;
const MAX_UPSTREAM_PAGES: usize = 5;

pub(super) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    let mut connection = acp::connection(reader, writer);
    let mut request = 0u32;
    acp::initialize(&mut connection, &mut request).await?;

    loop {
        enum Wake {
            Command(Option<SessionCommand>),
            Message(io::Result<super::acp::AcpMessage>)
        }

        let wake = race(async { Wake::Command(commands.next().await) }, async {
            Wake::Message(connection.next().await)
        })
        .await;

        let command = match wake {
            Wake::Command(Some(command)) => command,
            Wake::Command(None) => break,
            Wake::Message(Ok(super::acp::AcpMessage::Request { id, .. })) => {
                connection
                    .respond(
                        id,
                        Err(AcpRpcError {
                            code: -32601,
                            message: "History connection does not handle server requests.".into(),
                            data: None
                        })
                    )
                    .await?;
                continue;
            }
            Wake::Message(Ok(_)) => continue,
            Wake::Message(Err(error)) => return Err(error)
        };
        if let SessionCommand::History { query, cursor } = command {
            match _fetch_history(&mut connection, &mut request, &query, cursor.as_deref()).await {
                Ok(page) => {
                    events(SessionEvent::History(Ok(Box::new(page)))).map_err(io::Error::other)?;
                }
                Err(error) => {
                    if !acp::is_remote_error(&error) {
                        return Err(error);
                    }
                    let error = _map_rpc_history_error(error);
                    events(SessionEvent::History(Err(error))).map_err(io::Error::other)?;
                }
            }
        }
    }
    Ok(())
}

async fn _fetch_history<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut AcpConnection<R, W>,
    request: &mut u32,
    query: &str,
    cursor: Option<&str>
) -> io::Result<ProviderHistoryPage> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        let params = match cursor.filter(|value| !value.is_empty()) {
            Some(token) => json!({ "cursor": token }),
            None => json!({})
        };
        let result =
            acp::exchange_observed(connection, request, "session/list", params, |_, _| Ok(()))
                .await?;
        let sessions = _parse_sessions(&result)?
            .into_iter()
            .take(MAX_RETURNED_SESSIONS)
            .collect();
        let next_cursor = result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|next| _valid_cursor(next) && Some(*next) != cursor)
            .map(str::to_owned);
        return Ok(ProviderHistoryPage {
            sessions,
            next_cursor
        });
    }

    let offset = cursor
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if offset >= MAX_UPSTREAM_PAGES * MAX_RETURNED_SESSIONS {
        return Ok(ProviderHistoryPage::new(Vec::new()));
    }
    let mut upstream_cursor: Option<String> = None;
    let mut seen_cursors = HashSet::new();
    let mut seen_sessions = HashSet::new();
    let mut collected = Vec::new();

    let page_end = offset.saturating_add(PAGE_SIZE);
    for _ in 0..MAX_UPSTREAM_PAGES {
        let params = match &upstream_cursor {
            Some(token) => json!({ "cursor": token }),
            None => json!({})
        };
        let result =
            acp::exchange_observed(connection, request, "session/list", params, |_, _| Ok(()))
                .await?;
        for entry in _parse_sessions(&result)? {
            if _matches(&entry, &needle) && seen_sessions.insert(entry.session_id.clone()) {
                collected.push(entry);
                if collected.len() > page_end {
                    break;
                }
            }
            if seen_sessions.len() >= MAX_UPSTREAM_PAGES * MAX_RETURNED_SESSIONS {
                break;
            }
        }
        if collected.len() > page_end
            || seen_sessions.len() >= MAX_UPSTREAM_PAGES * MAX_RETURNED_SESSIONS
        {
            break;
        }
        match result.get("nextCursor").and_then(Value::as_str) {
            Some(next) if _valid_cursor(next) && seen_cursors.insert(next.to_owned()) => {
                upstream_cursor = Some(next.into());
            }
            _ => break
        }
    }

    if offset >= collected.len() {
        return Ok(ProviderHistoryPage::new(Vec::new()));
    }
    let end = page_end.min(collected.len());
    let next_cursor = (end < collected.len()).then(|| end.to_string());
    let sessions = collected.drain(offset..end).collect();
    Ok(ProviderHistoryPage {
        sessions,
        next_cursor
    })
}

fn _parse_sessions(result: &Value) -> io::Result<Vec<ProviderHistoryEntry>> {
    let sessions = result
        .get("sessions")
        .and_then(Value::as_array)
        .ok_or_else(|| io::Error::other("Antigravity returned invalid session list."))?;

    let mut entries = Vec::with_capacity(sessions.len().min(MAX_RETURNED_SESSIONS));
    for item in sessions {
        let Some(session_id) = item.get("sessionId").and_then(Value::as_str) else {
            continue;
        };
        let Some(cwd_raw) = item.get("cwd").and_then(Value::as_str) else {
            continue;
        };
        if session_id.is_empty()
            || session_id.len() > 128
            || session_id
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            continue;
        }
        let cwd = PathBuf::from(cwd_raw);
        if !cwd.is_absolute() {
            continue;
        }
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .map(|text| {
                text.chars()
                    .filter(|ch| !ch.is_control())
                    .take(120)
                    .collect::<String>()
            })
            .map(|cleaned| cleaned.trim().to_owned())
            .filter(|cleaned| !cleaned.is_empty());
        entries.push(ProviderHistoryEntry {
            session_id: session_id.into(),
            cwd,
            title
        });
        if entries.len() >= MAX_RETURNED_SESSIONS {
            break;
        }
    }
    Ok(entries)
}

fn _valid_cursor(cursor: &str) -> bool {
    !cursor.is_empty() && cursor.len() <= 512 && !cursor.chars().any(char::is_control)
}

fn _map_rpc_history_error(error: io::Error) -> io::Error {
    let is_method_not_found = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<AcpRpcError>())
        .is_some_and(|rpc| rpc.code == -32601);
    if is_method_not_found {
        io::Error::other(AcpRpcError {
            code: -32601,
            message: "This Antigravity CLI version does not support listing conversation history."
                .into(),
            data: None
        })
    } else {
        error
    }
}

fn _matches(entry: &ProviderHistoryEntry, needle: &str) -> bool {
    adapter_support::matches_history_query(
        needle,
        &[
            entry.title.as_deref(),
            Some(entry.cwd.to_string_lossy().as_ref()),
            Some(&entry.session_id)
        ]
    )
}

#[cfg(test)]
#[path = "../../tests/antigravity/history.rs"]
mod tests;
