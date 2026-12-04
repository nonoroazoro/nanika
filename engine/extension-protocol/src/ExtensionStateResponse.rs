use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "result", rename_all = "camelCase", deny_unknown_fields)]
pub enum ExtensionStateResponse {
    Read {
        schema_version: u32,
        revision: u64,
        value: serde_json::Value
    },
    Replaced {
        revision: u64
    },
    Conflict {
        current_revision: u64
    },
    Failed {
        kind: crate::ExtensionStateFailureKind
    }
}
