use nanika_protocol::{LocalizedText, message};
use serde_json::Value;

/// Convert Codex native activity into concise shared presentation, never TUI text.
pub(super) fn summary(item: &Value) -> Option<LocalizedText> {
    let kind = item.get("type")?.as_str()?;
    let (key, text) = match kind {
        "agentMessage" | "userMessage" | "reasoning" | "plan" => return None,
        "commandExecution" => {
            let actions = item.get("commandActions").and_then(Value::as_array);
            let explored = actions.filter(|actions| {
                !actions.is_empty()
                    && actions.iter().all(|action| {
                        matches!(
                            action.get("type").and_then(Value::as_str),
                            Some("read" | "search" | "listFiles")
                        )
                    })
            });
            if let Some(actions) = explored {
                let names = actions
                    .iter()
                    .take(4)
                    .filter_map(|action| {
                        ["name", "query", "path"]
                            .iter()
                            .find_map(|key| action.get(key).and_then(Value::as_str))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                ("conversation-activity-explored", names)
            } else {
                ("conversation-activity-ran", _string(item, "command"))
            }
        }
        "webSearch" => match item.pointer("/action/type").and_then(Value::as_str) {
            Some("openPage") => (
                "conversation-activity-opened",
                item.pointer("/action/url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .into()
            ),
            _ => ("conversation-activity-searched", _string(item, "query"))
        },
        "fileChange" => (
            "conversation-activity-edited",
            item.get("changes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(4)
                .filter_map(|change| change.get("path").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "mcpToolCall" | "dynamicToolCall" => ("conversation-activity-used", _string(item, "tool")),
        "functionCallOutput" => ("conversation-activity-used", _string(item, "name")),
        "imageView" => ("conversation-activity-opened", _string(item, "path")),
        "imageGeneration" => return Some(message("conversation-activity-image", [])),
        "contextCompaction" => return Some(message("conversation-activity-compacted", [])),
        _ => ("conversation-activity-used", kind.into())
    };
    // Native commands can contain huge scripts. The full original stays in its document.
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut excerpt: String = compact.chars().take(200).collect();
    if compact.chars().count() > 200 {
        excerpt.push('…');
    }
    Some(message(key, [("detail".into(), excerpt.into())]))
}

fn _string(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").into()
}
