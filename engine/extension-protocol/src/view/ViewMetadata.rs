use serde::{Deserialize, Serialize};

use crate::{LocalizedText, ViewMetadataValue};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ViewMetadata {
    pub title: LocalizedText,
    /// Offers copying the displayed value without interpreting localized labels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub copyable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub tone: Option<crate::ViewMetadataTone>,
    pub value: ViewMetadataValue
}
