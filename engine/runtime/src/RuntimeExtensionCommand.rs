/// Host-managed presentation and policy state for one manifest-declared extension command.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExtensionCommand {
    pub command: String,
    pub title: nanika_protocol::LocalizedText,
    pub description: nanika_protocol::LocalizedText,
    #[cfg_attr(feature = "typescript", ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<nanika_protocol::ActionIcon>,
    #[cfg_attr(feature = "typescript", ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_icon: Option<String>,
    pub style: nanika_protocol::ActionStyle,
    pub confirmable: bool,
    pub enabled: bool,
    pub require_confirmation: bool,
    #[serde(skip)]
    pub search_values: Vec<String>
}

use serde::Serialize;
