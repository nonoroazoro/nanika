use serde::{Deserialize, Serialize};

/// One quick-pick item inside [`crate::ViewSetupSection`], invoking an enabled view action.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewSetupItem {
    pub action_id: String,
    pub title: crate::LocalizedText
}
