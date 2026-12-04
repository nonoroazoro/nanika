#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderPermissionDecision {
    Selected(String),
    Cancelled
}
