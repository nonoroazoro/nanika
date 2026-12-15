use serde::{Deserialize, Serialize};

/// Declarative presentation hint for a bounded conversation selection control.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConversationSelectPresentation {
    Select,
    Scale,
    Segmented,
    Toggle
}
