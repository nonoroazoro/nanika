use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Preserve the native error payload without interpreting provider-specific failure cases.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct CodexRpcError {
    pub(crate) code: i64,
    pub(crate) message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) data: Option<Value>
}

impl std::fmt::Display for CodexRpcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CodexRpcError {}
