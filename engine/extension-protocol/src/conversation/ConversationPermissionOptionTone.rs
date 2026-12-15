use serde::{Deserialize, Serialize};

/// Presentation tone derived from native provider option semantics.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConversationPermissionOptionTone {
    #[default]
    Neutral,
    Allow,
    Deny
}
