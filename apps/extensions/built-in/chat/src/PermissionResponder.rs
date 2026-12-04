use crate::ProviderPermissionDecision;
use std::io::Result;

/// One-shot authority routed to the requesting provider connection.
pub struct PermissionResponder {
    _respond: Box<dyn FnOnce(Result<ProviderPermissionDecision>) -> Result<()> + Send>
}
impl PermissionResponder {
    pub fn new(
        respond: impl FnOnce(Result<ProviderPermissionDecision>) -> Result<()> + Send + 'static
    ) -> Self {
        Self {
            _respond: Box::new(respond)
        }
    }
    pub fn respond(self, response: ProviderPermissionDecision) -> Result<()> {
        (self._respond)(Ok(response))
    }
    pub fn respond_with_error(self, error: std::io::Error) -> Result<()> {
        (self._respond)(Err(error))
    }
}
