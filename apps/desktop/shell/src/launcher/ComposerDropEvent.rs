use serde::Serialize;

/// Host-validated native file drop bound to one live conversation route and binding.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum ComposerDropEvent {
    Files {
        #[serde(rename = "routeId")]
        route_id: u64,
        binding: String,
        x: f64,
        y: f64,
        files: Vec<nanika_protocol::ConversationPromptPart>
    },
    Error {
        #[serde(rename = "routeId")]
        route_id: u64,
        binding: String,
        x: f64,
        y: f64,
        error: nanika_host::OperationError
    }
}
