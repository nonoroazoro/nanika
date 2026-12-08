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
    fn model_group(&self, _value: &str) -> Option<String> {
        None
    }
    fn mode_copy(
        &self,
        _id: &str
    ) -> Option<(
        nanika_protocol::LocalizedText,
        nanika_protocol::LocalizedText
    )> {
        None
    }
    fn sign_in_hint(&self) -> nanika_protocol::LocalizedText {
        nanika_protocol::message("context-sign-in-required", [])
    }
    fn data_root(&self) -> io::Result<std::path::PathBuf>;
    fn completions(&self) -> Vec<String>;
    fn parse_input(&self, prompt: &crate::ProviderPrompt) -> Result<ProviderInput, String>;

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
