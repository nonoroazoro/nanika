use serde::{Deserialize, Serialize};

/// Semantic importance, independent of the speaker and localized message text.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConversationMessageSeverity {
    Info,
    Warning,
    Error,
    Critical
}
