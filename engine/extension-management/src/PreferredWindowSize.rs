use serde::{Deserialize, Serialize};

/// Host-owned presets, not authority to choose native coordinates or arbitrary dimensions.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PreferredWindowSize {
    #[default]
    Compact,
    Expanded
}
