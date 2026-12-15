use serde::{Deserialize, Serialize};

use crate::LocalizedText;

use crate::{Action, ViewItemIcon};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListItem {
    pub id: String,
    pub title: LocalizedText,
    pub subtitle: Option<LocalizedText>,
    pub icon: Option<ViewItemIcon>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "typescript", ts(as = "Option<bool>", optional))]
    pub muted: bool,
    pub actions: Vec<Action>
}
