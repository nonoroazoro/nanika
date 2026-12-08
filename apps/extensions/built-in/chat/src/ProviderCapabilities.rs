/// Explicit provider capability flags driving shared Chat presentation and command surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub history: bool,
    pub rename: bool,
    pub modes: bool,
    pub models: bool
}

impl ProviderCapabilities {
    /// All conversation capabilities enabled (e.g. Codex App Server).
    pub const fn full() -> Self {
        Self {
            history: true,
            rename: true,
            modes: true,
            models: true
        }
    }

    /// Minimal turn-only provider without native history, rename, modes or models.
    pub const fn minimal() -> Self {
        Self {
            history: false,
            rename: false,
            modes: false,
            models: false
        }
    }
}
