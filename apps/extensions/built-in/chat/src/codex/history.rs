use super::{
    CodexConnection,
    session::{exchange, exchange_observed},
    updates
};
use crate::session::SessionEvent;
use futures_lite::io::{AsyncRead, AsyncWrite};
use serde_json::{Value, json};
use std::{collections::HashSet, io};

/// Native title search and cursor listing. No client-side filtering or filesystem scan.
pub(super) async fn list<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    query: &str,
    cursor: Option<String>,
    notify: impl FnMut(&str, &Value) -> io::Result<()>
) -> io::Result<Box<nanika_extension_chat::ProviderHistoryPage>> {
    let page = exchange_observed(
        connection,
        request,
        "thread/list",
        json!({
            "cursor":cursor, "limit":50, "sortKey":"updated_at", "searchTerm":query, "modelProviders":[]
        }),
        notify
    )
    .await?;
    let data = page
        .get("data")
        .and_then(Value::as_array)
        .filter(|data| data.len() <= 256)
        .ok_or_else(|| io::Error::other("Invalid native history page."))?;
    let next = _cursor(page.get("nextCursor"))?;
    let sessions = data
        .iter()
        .map(|thread| {
            let session_id = updates::identifier(thread, "id")?.into();
            let cwd = updates::string(thread, "cwd")?.into();
            let title = thread
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| thread.get("preview").and_then(Value::as_str))
                .map(str::to_owned);
            Ok(crate::ProviderHistoryEntry {
                session_id,
                cwd,
                title
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Box::new(crate::ProviderHistoryPage {
        sessions,
        next_cursor: next
    }))
}

const MAX_HISTORY_PAGES: usize = 2_048;
const MAX_HISTORY_ITEMS: usize = 32_768;

/// Hydrate one continuous native transcript before publishing the restored conversation.
/// Legacy history pages turns; paginated history pages items to avoid fetching a giant turn.
pub(super) async fn hydrate<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    response: &Value,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>
) -> io::Result<()> {
    let thread = response
        .get("thread")
        .ok_or_else(|| io::Error::other("Native resume has no thread."))?;
    let id = updates::identifier(thread, "id")?;
    if thread.pointer("/status/type").and_then(Value::as_str) == Some("active") {
        return Err(io::Error::other(
            "The native conversation already has an active turn."
        ));
    }
    let paginated = thread.get("historyMode").and_then(Value::as_str) == Some("paginated");
    let method = if paginated {
        "thread/items/list"
    } else {
        "thread/turns/list"
    };
    let initial = if paginated {
        "itemsBackwardsCursor"
    } else {
        "turnsBackwardsCursor"
    };
    let mut cursor = _cursor(response.get(initial))?;
    let mut cursors = HashSet::new();
    let spool = rusqlite::Connection::open("").map_err(io::Error::other)?;
    spool.execute_batch("PRAGMA cache_size=-4096; CREATE TABLE items(position INTEGER PRIMARY KEY, turn TEXT NOT NULL, id TEXT NOT NULL, value TEXT NOT NULL, UNIQUE(turn,id));").map_err(io::Error::other)?;
    let mut total_items = 0usize;
    loop {
        if cursors.len() >= MAX_HISTORY_PAGES {
            return Err(io::Error::other("Native history exceeded display bounds."));
        }
        if !cursors.insert(cursor.clone()) {
            return Err(io::Error::other("Native history cursor did not advance."));
        }
        let mut params = json!({"threadId": id, "cursor": cursor, "sortDirection": "desc", "limit": if paginated { 16 } else { 1 }});
        if !paginated {
            params["itemsView"] = json!("full");
        }
        let page = exchange(connection, request, method, params).await?;
        let data = page
            .get("data")
            .and_then(Value::as_array)
            .filter(|data| data.len() <= if paginated { 16 } else { 1 })
            .ok_or_else(|| io::Error::other("Invalid native transcript page."))?;
        for entry in data {
            let (turn, page_items) =
                if paginated {
                    (
                        updates::identifier(entry, "turnId")?,
                        vec![entry.get("item").ok_or_else(|| {
                            io::Error::other("Native history entry has no item.")
                        })?]
                    )
                } else {
                    if entry.get("status").and_then(Value::as_str) == Some("inProgress") {
                        return Err(io::Error::other(
                            "The native conversation already has an active turn."
                        ));
                    }
                    if entry
                        .get("itemsView")
                        .and_then(Value::as_str)
                        .is_some_and(|view| view != "full")
                    {
                        return Err(io::Error::other(
                            "Codex did not return full transcript items."
                        ));
                    }
                    let entries = entry
                        .get("items")
                        .and_then(Value::as_array)
                        .ok_or_else(|| io::Error::other("Native history turn has no items."))?;
                    (
                        updates::identifier(entry, "id")?,
                        entries.iter().rev().collect()
                    )
                };
            for item in page_items {
                if total_items >= MAX_HISTORY_ITEMS {
                    return Err(io::Error::other("Native history exceeded display bounds."));
                }
                total_items += 1;
                let identity = (turn.to_owned(), updates::identifier(item, "id")?.to_owned());
                let mut message = super::content::decode(item)?;
                message.turn_id = Some(turn.to_owned());
                if !paginated {
                    message.turn_duration_ms = super::timing::duration(entry);
                }
                message.timestamp = message
                    .timestamp
                    .or_else(|| super::content::timestamp(entry));
                spool
                    .execute(
                        "INSERT OR IGNORE INTO items(turn,id,value) VALUES(?1,?2,?3)",
                        rusqlite::params![
                            identity.0,
                            identity.1,
                            serde_json::to_string(&message).map_err(io::Error::other)?
                        ]
                    )
                    .map_err(io::Error::other)?;
            }
        }
        cursor = _cursor(page.get("nextCursor"))?;
        if cursor.is_none() {
            break;
        }
    }
    // Descending provider pages become ascending source order on disk, without holding bodies in RAM.
    let mut statement = spool
        .prepare("SELECT value FROM items ORDER BY position DESC")
        .map_err(io::Error::other)?;
    let records = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(io::Error::other)?;
    for record in records {
        let item =
            serde_json::from_str(&record.map_err(io::Error::other)?).map_err(io::Error::other)?;
        updates::publish(
            events,
            SessionEvent::Message {
                session: id.into(),
                message: item,
                append: false
            }
        )?;
    }
    if paginated {
        super::timing::publish(connection, request, id, events).await?;
    }
    Ok(())
}

pub(super) fn _cursor(value: Option<&Value>) -> io::Result<Option<String>> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(cursor))
            if !cursor.is_empty()
                && cursor.len() <= 4096
                && !cursor.chars().any(char::is_control) =>
        {
            Ok(Some(cursor.clone()))
        }
        _ => Err(io::Error::other("Invalid native history cursor."))
    }
}

#[cfg(test)]
#[path = "../../tests/codex/history.rs"]
mod tests;

/// History needs only the RPC handshake, not account, model or draft initialization.
pub(super) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    writer: W,
    mut commands: futures_channel::mpsc::Receiver<crate::session::SessionCommand>,
    events: impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    use futures_lite::StreamExt;
    let mut connection = super::open_connection(reader, writer, 1_048_576.try_into().unwrap());
    let mut request = 0;
    exchange(
        &mut connection,
        &mut request,
        "initialize",
        json!({
            "clientInfo": {"name":"nanika", "version":env!("CARGO_PKG_VERSION")}, "capabilities":{}
        })
    )
    .await?;
    connection.notify("initialized", None).await?;
    while let Some(command) = commands.next().await {
        if let crate::session::SessionCommand::History { query, cursor } = command {
            let result = list(&mut connection, &mut request, &query, cursor, |_, _| Ok(())).await;
            let fatal = result.as_ref().err().is_some_and(|error| {
                !error
                    .get_ref()
                    .is_some_and(|inner| inner.is::<super::CodexRpcError>())
            });
            updates::publish(&events, SessionEvent::History(result))?;
            if fatal {
                return Err(io::Error::other(
                    "Native history transport failed and must restart."
                ));
            }
        } else {
            return Err(io::Error::other(
                "Conversation command sent to history transport."
            ));
        }
    }
    Ok(())
}
