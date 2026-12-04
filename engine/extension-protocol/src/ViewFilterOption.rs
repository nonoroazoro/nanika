use serde::{Deserialize, Serialize};

use crate::LocalizedText;

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ViewFilterOption {
    pub value: String,
    pub title: LocalizedText,
    /// Optional presentation group; order within each group follows the option list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub group: Option<LocalizedText>
}
