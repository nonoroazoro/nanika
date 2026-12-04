use super::{CodexConnection, session::exchange, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use serde_json::{Value, json};
use std::{collections::HashSet, io};

pub(super) async fn load<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32
) -> io::Result<(Vec<(String, String)>, Option<String>)> {
    let mut models = Vec::new();
    let mut default = None;
    let mut seen = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..4 {
        if !cursors.insert(cursor.clone()) {
            return Err(io::Error::other("Native model cursor did not advance."));
        }
        let page = exchange(
            connection,
            request,
            "model/list",
            json!({"limit": 32, "cursor": cursor, "includeHidden": false})
        )
        .await?;
        let entries = page
            .get("data")
            .and_then(Value::as_array)
            .filter(|entries| entries.len() <= 32)
            .ok_or_else(|| io::Error::other("Invalid native model page."))?;
        for entry in entries {
            if entry.get("hidden").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let model = updates::identifier(entry, "model")?;
            let name = updates::identifier(entry, "displayName")?;
            if entry.get("isDefault").and_then(Value::as_bool) == Some(true) {
                default = Some(model.to_owned());
            }
            if seen.insert(model.to_owned()) {
                models.push((model.into(), name.into()));
            }
        }
        cursor = match page.get("nextCursor") {
            None | Some(Value::Null) => None,
            Some(Value::String(value))
                if !value.is_empty()
                    && value.len() <= 4096
                    && !value.chars().any(char::is_control) =>
            {
                Some(value.clone())
            }
            _ => return Err(io::Error::other("Invalid native model cursor."))
        };
        if cursor.is_none() {
            return Ok((models, default));
        }
    }
    Err(io::Error::other(
        "Native model catalog exceeded its page limit."
    ))
}
