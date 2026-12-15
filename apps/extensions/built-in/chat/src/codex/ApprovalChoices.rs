use super::CodexRpcError;
use nanika_extension_chat::ProviderPermissionDecision;
use serde_json::Value;

/// Each native permission method has its own denial/cancellation response shape.
pub(super) struct ApprovalChoices {
    pub(super) description: nanika_protocol::LocalizedText,
    pub(super) labels: Vec<nanika_protocol::LocalizedText>,
    pub(super) responses: Vec<Value>,
    pub(super) cancelled: Value
}

impl ApprovalChoices {
    pub(super) fn resolve(
        &self,
        response: std::io::Result<ProviderPermissionDecision>
    ) -> Result<Value, CodexRpcError> {
        let error = || CodexRpcError {
            code: -32602,
            message: "Permission request or choice could not be presented completely.".into(),
            data: None
        };
        match response.map_err(|_| error())? {
            ProviderPermissionDecision::Selected(selected) => selected
                .parse::<usize>()
                .ok()
                .and_then(|index| self.responses.get(index).cloned())
                .ok_or_else(error),
            ProviderPermissionDecision::Cancelled => Ok(self.cancelled.clone())
        }
    }
}
