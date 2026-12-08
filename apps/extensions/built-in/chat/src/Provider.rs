use crate::ProviderDiscoverySpec;
use serde::{Deserialize, Serialize};

/// Stable configuration identity, independent of installation paths and native session IDs.
/// Every listed provider is required; catalog membership never implies installed or ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Codex,
    Claude,
    Grok,
    OpenCode,
    Cursor
}

impl Provider {
    /// Discovery never substitutes one provider's implementation for another.
    pub fn adapter(self) -> std::io::Result<&'static dyn crate::ProviderAdapter> {
        match self {
            Self::Codex => Ok(&crate::codex::CodexAdapter),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                format!("{} connection is not implemented.", self.name())
            ))
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Grok => "grok",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor"
        }
    }

    pub const ALL: [Self; 5] = [
        Self::Codex,
        Self::Claude,
        Self::Grok,
        Self::OpenCode,
        Self::Cursor
    ];

    /// Native product names are discovery labels, not model or account claims.
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Grok => "Grok Build",
            Self::OpenCode => "OpenCode",
            Self::Cursor => "Cursor"
        }
    }

    /// Locate candidates by name, then verify identity before admitting an installation.
    /// In particular, an arbitrary `agent` executable is not evidence of Cursor.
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
                macos_fallback_paths: &[".claude/local/claude"],
                needs_help_probe: false,
                match_identity: |version, _| version.trim().ends_with("(Claude Code)")
            },
            Self::Grok => ProviderDiscoverySpec {
                executable_name: "grok",
                macos_fallback_paths: &[".grok/bin/grok"],
                needs_help_probe: true,
                match_identity: |_, help| help.is_some_and(|text| text.contains("Grok Build"))
            },
            Self::OpenCode => ProviderDiscoverySpec {
                executable_name: "opencode",
                macos_fallback_paths: &[],
                needs_help_probe: true,
                match_identity: |_, help| help.is_some_and(|text| text.contains("opencode acp"))
            },
            Self::Cursor => ProviderDiscoverySpec {
                executable_name: "agent",
                macos_fallback_paths: &[],
                needs_help_probe: true,
                match_identity: |_, help| {
                    help.is_some_and(|text| text.lines().any(|line| line.trim() == "Cursor Agent"))
                }
            }
        }
    }
}
