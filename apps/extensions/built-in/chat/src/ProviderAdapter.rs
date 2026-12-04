use crate::{ProviderInput, ProviderSession};
use std::{future::Future, io, pin::Pin};

/// Each CLI owns its syntax, launch arguments and wire protocol. Shared Chat code owns
/// presentation, process supervision and routing; it must not emulate unsupported CLI commands.
pub trait ProviderAdapter: Sync {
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
    fn launch_arguments(&self) -> &'static [&'static str];
    fn completions(&self) -> Vec<String>;
    fn parse_input(&self, prompt: &crate::ProviderPrompt) -> Result<ProviderInput, String>;
    /// Read-only inventory transport, without initializing a conversation.
    fn run_history(
        &self,
        session: ProviderSession
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>>;
    fn run(&self, session: ProviderSession) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>>;
}
