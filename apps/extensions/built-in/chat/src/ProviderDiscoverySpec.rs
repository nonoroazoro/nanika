/// Declarative executable resolution and identity verification rules for a provider CLI.
#[derive(Debug, Clone, Copy)]
pub struct ProviderDiscoverySpec {
    pub executable_name: &'static str,
    pub macos_fallback_paths: &'static [&'static str],
    pub needs_help_probe: bool,
    pub match_identity: fn(version: &str, help: Option<&str>) -> bool
}
