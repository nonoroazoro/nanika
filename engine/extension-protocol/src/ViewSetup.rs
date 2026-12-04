use serde::{Deserialize, Serialize};

/// Direct entry actions shown before a conversation starts.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewSetup {
    pub title: crate::LocalizedText,
    pub description: crate::LocalizedText,
    pub primary_action_id: String,
    pub secondary_action_ids: Vec<String>
}
