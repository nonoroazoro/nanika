use serde::{Deserialize, Serialize};

/// Semantic emphasis for metadata values rendered by the host.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ViewMetadataTone {
    Positive,
    Warning,
    Danger,
    Muted
}
