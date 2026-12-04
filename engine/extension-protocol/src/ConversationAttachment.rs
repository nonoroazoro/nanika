use serde::{Deserialize, Serialize};

/// Immutable attachment source delivered through the same scoped read lane as message text.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationAttachment {
    pub label: String,
    pub source: crate::TextDocument
}
