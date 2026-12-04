use serde::Deserialize;

/// Route- and binding-scoped request for host-owned file selection.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PickComposerFilesRequest {
    pub(crate) session_id: u64,
    pub(crate) route_id: u64,
    pub(crate) binding: String
}
