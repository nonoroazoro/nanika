use serde::Serialize;

/// Host-owned input authority, delivered even when the extension view itself is unchanged.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationInputSnapshot {
    pub(crate) route_id: u64,
    pub(crate) binding: String,
    /// Null means the sequence is exhausted. A frontend must never wrap it to one.
    pub(crate) next_submission: Option<std::num::NonZeroU32>,
    pub(crate) consumed_permissions: Vec<String>
}
