use serde::{Deserialize, Serialize};

/// Semantic artwork or an opaque icon in the owning extension's cache.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ViewItemIcon {
    Chat,
    Terminal,
    Back,
    Next,
    Text,
    Files,
    Image,
    Package { path: String },
    Native(crate::IconReference)
}
