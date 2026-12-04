use serde::{Deserialize, Serialize};

use crate::LocalizedText;

use crate::ListItem;

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListSection {
    pub id: String,
    pub title: Option<LocalizedText>,
    /// Zero-based position of the first delivered item within this section.
    pub offset: usize,
    /// Number of known matches, including undelivered rows.
    /// For cursor-backed lists this is the loaded prefix, including while loading or after an error.
    /// ListView.has_more controls continuation requests, not whether this count is exhaustive.
    pub total: usize,
    pub items: Vec<ListItem>
}
