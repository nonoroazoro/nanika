use crate::ProviderDiscoverySpec;
use serde::{Deserialize, Serialize};

/// Stable configuration identity, independent of installation paths and native session IDs.
/// Every listed provider is required; catalog membership never implies installed or ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Codex,
    Claude,
    Antigravity
}

impl Provider {
    /// Discovery never substitutes one provider's implementation for another.
    pub fn adapter(self) -> &'static dyn crate::ProviderAdapter {
        match self {
            Self::Codex => &crate::codex::CodexAdapter,
            Self::Claude => &crate::claude::ClaudeAdapter,
            Self::Antigravity => &crate::antigravity::AntigravityAdapter
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "antigravity"
        }
    }

    pub const ALL: [Self; 3] = [Self::Codex, Self::Claude, Self::Antigravity];

    /// Native product names are discovery labels, not model or account claims.
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Antigravity => "Antigravity"
        }
    }

    /// Locate candidates by name, then verify identity before admitting an installation.
    pub fn executable_name(self) -> &'static str {
        self.discovery_spec().executable_name
    }

    /// Returns the provider's declarative CLI discovery and identity verification specification.
    pub fn discovery_spec(self) -> ProviderDiscoverySpec {
        match self {
            Self::Codex => ProviderDiscoverySpec {
                executable_name: "codex",
                macos_fallback_paths: &[],
                needs_help_probe: false,
                match_identity: |version, _| version.trim().starts_with("codex-cli ")
            },
            Self::Claude => ProviderDiscoverySpec {
                executable_name: "claude",
                macos_fallback_paths: &[".local/bin/claude", ".claude/local/claude"],
                needs_help_probe: false,
                match_identity: |version, _| version.trim().ends_with("(Claude Code)")
            },
            Self::Antigravity => ProviderDiscoverySpec {
                executable_name: "agy",
                macos_fallback_paths: &[".local/bin/agy"],
                needs_help_probe: true,
                match_identity: |_, help| {
                    help.is_some_and(|text| text.contains("Usage of agy:") && text.contains("acp"))
                }
            }
        }
    }
}
