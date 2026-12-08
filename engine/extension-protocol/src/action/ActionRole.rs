use serde::{Deserialize, Serialize};

/// Semantic role distinguishing host-recognized controls from visual icon choices.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ActionRole {
    Stop
}
