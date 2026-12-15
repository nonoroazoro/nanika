use std::path::PathBuf;

/// Explicit user preferences only. Discovered defaults and authentication never live here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSettings {
    pub provider: crate::Provider,
    pub enabled: bool,
    pub executable: Option<PathBuf>,
    pub proxy: Option<String>
}
