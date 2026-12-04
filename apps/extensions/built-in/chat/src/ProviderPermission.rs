/// Complete consent input and opaque choices, interpreted only by the provider.
#[derive(Debug)]
pub struct ProviderPermission {
    pub session_id: String,
    pub input: serde_json::Value,
    pub options: Vec<crate::ProviderPermissionOption>
}
