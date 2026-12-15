use serde::{Deserialize, Serialize};

/// A bounded session option whose identities come from the current provider publication.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationSelect {
    pub id: String,
    pub title: crate::LocalizedText,
    pub selected_value: String,
    pub options: Vec<crate::ViewFilterOption>,
    /// Replace this compact summary entry with the select instead of duplicating its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub summary_index: Option<u8>,
    /// Declarative presentation hint; defaults to a standard dropdown select when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub presentation: Option<crate::ConversationSelectPresentation>,
    /// Cohesive configuration card identifier linking related controls into one popover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub group: Option<String>,
    pub enabled: bool
}
