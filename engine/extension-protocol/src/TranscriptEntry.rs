use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranscriptEntry {
    pub ordinal: usize,
    pub message: crate::ConversationMessage,
    /// A bounded plain-text outline label, never another source of message content.
    pub preview: String
}
