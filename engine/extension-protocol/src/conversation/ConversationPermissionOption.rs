use serde::{Deserialize, Serialize};

/// Opaque provider choice, not a host command or an implicit default grant.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationPermissionOption {
    pub id: String,
    pub title: crate::LocalizedText,
    #[serde(default)]
    pub tone: crate::ConversationPermissionOptionTone
}
