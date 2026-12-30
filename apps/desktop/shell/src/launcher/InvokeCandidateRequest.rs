use serde::Deserialize;

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InvokeCandidateRequest {
    pub(crate) session_id: u64,
    pub(crate) request_id: u64,
    pub(crate) result_revision: u64,
    pub(crate) extension_id: String,
    pub(crate) entry_id: String,
    pub(crate) action_id: String,
    pub(crate) invocation: nanika_protocol::ActionInvocation,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<bool>", optional))]
    pub(crate) disable_confirmation: bool
}
