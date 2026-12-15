use serde::Deserialize;

/// Session-scoped request to open or reveal a validated local file link.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OpenLocalFileRequest {
    pub(crate) session_id: u64,
    pub(crate) target: String
}
