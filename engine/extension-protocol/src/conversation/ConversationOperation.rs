use serde::{Deserialize, Serialize};

/// Acknowledges a submission without putting its draft or provider transcript in the view.
/// The sequence is scoped to the current conversation binding, not a native session record.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationOperation {
    pub submission_id: std::num::NonZeroU32,
    pub state: crate::ConversationOperationState
}
