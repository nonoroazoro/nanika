use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ConversationOperationState {
    Pending {},
    Admitted {},
    Completed {},
    Replaced {
        #[serde(rename = "previousBinding")]
        previous_binding: String
    },
    Failed {
        message: crate::LocalizedText
    }
}
