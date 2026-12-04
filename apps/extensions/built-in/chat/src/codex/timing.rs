use super::{CodexConnection, session::exchange, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use serde_json::{Value, json};
use std::{collections::HashSet, io};

/// Native duration is authoritative; the fallback uses only native turn timestamps.
pub(super) fn duration(turn: &Value) -> Option<u64> {
    turn.get("durationMs")
        .and_then(Value::as_u64)
        .filter(|duration| *duration <= 604_800_000)
        .or_else(|| {
            let start = turn.get("startedAt")?.as_u64()?;
            let end = turn.get("completedAt")?.as_u64()?;
            if end > 253_402_300_799 {
                return None;
            }
            end.checked_sub(start)?
                .checked_mul(1000)
                .filter(|duration| *duration <= 604_800_000)
        })
}

#[cfg(test)]
#[path = "../../tests/codex/timing.rs"]
mod tests;

const MAX_TIMING_PAGES: usize = 2_048;

/// Stream native turn timing independently of message payload storage.
pub(super) async fn publish<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32,
    thread: &str,
    events: &impl Fn(crate::session::SessionEvent) -> std::io::Result<()>
) -> io::Result<()> {
    let mut cursor = None;
    let mut seen = HashSet::new();
    loop {
        if seen.len() >= MAX_TIMING_PAGES {
            return Err(io::Error::other("Native history exceeded display bounds."));
        }
        if !seen.insert(cursor.clone()) {
            return Err(io::Error::other(
                "Native turn timing cursor did not advance."
            ));
        }
        let page = exchange(connection, request, "thread/turns/list", json!({"threadId":thread,"cursor":cursor,"limit":64,"sortDirection":"desc","itemsView":"notLoaded"})).await?;
        let turns = page
            .get("data")
            .and_then(Value::as_array)
            .filter(|items| items.len() <= 64)
            .ok_or_else(|| io::Error::other("Invalid native turn timing page."))?;
        for turn in turns {
            updates::publish(
                events,
                crate::session::SessionEvent::TurnTiming {
                    session: thread.into(),
                    turn_id: updates::identifier(turn, "id")?.into(),
                    duration_ms: duration(turn)
                }
            )?;
        }
        cursor = super::history::_cursor(page.get("nextCursor"))?;
        if cursor.is_none() {
            break;
        }
    }
    Ok(())
}
