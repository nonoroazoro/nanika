use crate::{HistoryLaunchContext, ProviderCapabilities, ProviderInput, SessionLaunchContext};
use std::{future::Future, io, pin::Pin};

/// Each CLI owns its syntax, launch arguments, capabilities and wire protocol. Shared Chat code owns
/// presentation, process supervision and routing; it must not emulate unsupported CLI commands.
pub trait ProviderAdapter: Sync {
    /// Declares which optional conversation features this provider natively supports.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Explain recognized provider failures without changing their original diagnostic text.
    fn explain_error(&self, _error: &str) -> Option<nanika_protocol::LocalizedText> {
        None
    }
    /// Reports whether an error reflects a transient transport disconnect/network issue.
    fn is_retryable_error(&self, error: &str) -> bool {
        let error = error.to_ascii_lowercase();
        [
            "connection reset",
            "connection refused",
            "connection timed out",
            "network is unreachable",
            "temporary failure in name resolution",
            "closed its output",
            "timed out",
            "http 502",
            "http 503",
            "http 504"
        ]
        .iter()
        .any(|cause| error.contains(cause))
    }

    /// Reports whether a failure indicates an unreachable proxy or transport layer error.
    fn looks_like_network_error(&self, error: &str) -> bool {
        crate::proxy_probe::looks_like_network_error(error)
    }
    fn model_group(&self, _value: &str) -> Option<String> {
        None
    }
    fn sign_in_hint(&self) -> nanika_protocol::LocalizedText {
        nanika_protocol::message("context-sign-in-required", [])
    }
    fn data_root(&self) -> io::Result<std::path::PathBuf>;
    fn completions(&self) -> Vec<String>;
    fn parse_input(
        &self,
        prompt: &crate::ProviderPrompt,
        native_commands: &[String]
    ) -> Result<ProviderInput, String>;

    /// Runs a read-only history transport with adapter-owned process/transport lifetime.
    fn run_history(
        &self,
        ctx: HistoryLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>>;

    /// Runs a conversation session transport with adapter-owned process/transport lifetime.
    fn run_session(
        &self,
        ctx: SessionLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>>;
}
