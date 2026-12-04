use serde::{Deserialize, Serialize};

/// Instance-scoped operations. Namespace and storage paths are host-owned.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "operation", rename_all = "camelCase", deny_unknown_fields)]
pub enum ExtensionStateRequest {
    Read {},
    Replace {
        expected_revision: u64,
        value: serde_json::Value
    }
}
