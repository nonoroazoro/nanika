use serde::{Deserialize, Serialize};

/// Optional quick-pick section shown below primary setup actions.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewSetupSection {
    pub title: crate::LocalizedText,
    pub items: Vec<crate::ViewSetupItem>
}
