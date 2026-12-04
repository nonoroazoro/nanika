use nanika_protocol::ConversationPromptPart;
use serde_json::{Value, json};

/// Encode native input without flattening attachment order or inventing CLI marker syntax.
pub(super) fn input(prompt: &crate::ProviderPrompt) -> Vec<Value> {
    prompt
        .parts
        .iter()
        .map(|part| match part {
            ConversationPromptPart::Text { text } => {
                json!({"type":"text","text":text,"text_elements":[]})
            }
            ConversationPromptPart::File {
                path, image: true, ..
            } => json!({"type":"localImage","path":path}),
            ConversationPromptPart::File { path, name, .. } => {
                json!({"type":"mention","name":name,"path":path})
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/codex/prompt.rs"]
mod tests;
