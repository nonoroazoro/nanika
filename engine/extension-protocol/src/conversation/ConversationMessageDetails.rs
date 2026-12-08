use serde::{Deserialize, Serialize};

/// Provider-neutral presentation data. Missing native timing is never inferred from load time.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationMessageDetails {
    pub timestamp: Option<i64>,
    pub activity: bool,
    /// Native execution identity, scoped to this conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub turn_id: Option<String>,
    /// Wall-clock duration of the whole native turn, never a sum of tool durations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub turn_duration_ms: Option<u64>,
    /// Provider-decoded, bounded activity description. Raw documents remain separate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub summary: Option<crate::LocalizedText>,
    pub duration_ms: Option<u64>,
    pub attachments: Vec<crate::ConversationAttachment>
}
