use serde::{Deserialize, Serialize};

/// Message bodies are read through immutable TextRead revisions, not repeated in each view.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationMessage {
    pub id: String,
    pub role: crate::ConversationMessageRole,
    pub severity: Option<crate::ConversationMessageSeverity>,
    pub label: Option<crate::LocalizedText>,
    /// True when an in-progress activity was interrupted before settling.
    #[serde(default, skip_serializing_if = "_is_false")]
    #[cfg_attr(feature = "typescript", ts(as = "Option<bool>", optional))]
    pub interrupted: bool,
    /// Optional human-readable explanation; the document remains the original diagnostic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub explanation: Option<crate::LocalizedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub details: Option<crate::ConversationMessageDetails>,
    pub document: crate::TextDocument
}

impl ConversationMessage {
    pub fn validate(&self) -> Result<(), String> {
        crate::view::validate_id("conversation message id", &self.id)?;
        self.document.validate()?;
        for (text, limit) in [(&self.label, 256), (&self.explanation, 2048)] {
            if let Some(text) = text {
                text.validate_literals(|value| {
                    crate::view::validate_text("message text", value, limit, false)
                })?;
            }
        }
        if let Some(details) = &self.details {
            if details
                .timestamp
                .is_some_and(|value| !(0..=253_402_300_799).contains(&value))
                || details.duration_ms.is_some_and(|value| value > 604_800_000)
                || details
                    .turn_duration_ms
                    .is_some_and(|value| value > 604_800_000)
                || details.attachments.len() > 8
            {
                return Err("conversation message details exceed their limits".into());
            }
            if let Some(turn) = &details.turn_id {
                crate::view::validate_id("turn identity", turn)?;
            }
            if let Some(text) = &details.summary {
                text.validate_literals(|value| {
                    crate::view::validate_text("activity summary", value, 1024, false)
                })?;
            }
            let mut ids = std::collections::HashSet::from([self.document.id.as_str()]);
            for attachment in &details.attachments {
                attachment.source.validate()?;
                crate::view::validate_text(
                    "conversation attachment label",
                    &attachment.label,
                    1024,
                    false
                )?;
                if attachment.source.utf16_length > crate::MAX_CONVERSATION_ATTACHMENT_CHARS
                    || !ids.insert(&attachment.source.id)
                {
                    return Err("invalid conversation attachment".into());
                }
            }
        }
        Ok(())
    }
}

fn _is_false(value: &bool) -> bool {
    !*value
}
