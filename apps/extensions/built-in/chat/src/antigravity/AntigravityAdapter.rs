use crate::{
    HistoryLaunchContext, ProviderAdapter, ProviderCapabilities, ProviderInput,
    SessionLaunchContext
};
use nanika_platform::ResolvedExecutable;
use std::{future::Future, io, path::Path, pin::Pin, process::Command};

/// Antigravity ACP stdio adapter.
pub struct AntigravityAdapter;

impl AntigravityAdapter {
    /// Builds the process command for spawning `agy acp --stdio` in `directory`.
    pub fn launch_command(
        executable: &ResolvedExecutable,
        directory: &Path
    ) -> io::Result<Command> {
        let mut command = crate::adapter_support::base_launch_command(executable, directory)?;
        command.args(["acp", "--stdio"]);
        Ok(command)
    }
}

impl ProviderAdapter for AntigravityAdapter {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            history: true,
            rename: false,
            modes: true,
            models: true
        }
    }

    fn explain_error(&self, error: &str) -> Option<nanika_protocol::LocalizedText> {
        let lower = error.to_ascii_lowercase();
        if lower.contains("unauthenticated")
            || lower.contains("authentication required")
            || lower.contains("auth required")
            || lower.contains("not logged in")
            || lower.contains("--login")
            || lower.contains("please sign in")
        {
            Some(self.sign_in_hint())
        } else {
            None
        }
    }

    fn looks_like_network_error(&self, error: &str) -> bool {
        let lower = error.to_ascii_lowercase();
        crate::proxy_probe::looks_like_network_error(error)
            || lower.contains("unknown model key")
            || lower.contains("failed_precondition")
    }

    fn model_group(&self, value: &str) -> Option<String> {
        let lower = value.to_ascii_lowercase();
        if lower.contains("orchestrator") {
            Some("Orchestrator".into())
        } else if lower.starts_with("gemini-") {
            Some("Gemini".into())
        } else if lower.starts_with("claude-") {
            Some("Claude".into())
        } else if lower.starts_with("gpt-") {
            Some("GPT".into())
        } else {
            None
        }
    }

    fn sign_in_hint(&self) -> nanika_protocol::LocalizedText {
        nanika_protocol::message("context-antigravity-sign-in-required", [])
    }

    fn data_root(&self) -> io::Result<std::path::PathBuf> {
        directories::UserDirs::new()
            .map(|dirs| dirs.home_dir().join(".gemini").join("antigravity-cli"))
            .filter(|root| root.is_absolute())
            .ok_or_else(|| io::Error::other("Antigravity data root is unavailable."))
    }

    fn completions(&self) -> Vec<String> {
        ["/new", "/resume", "/permissions"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn parse_input(
        &self,
        prompt: &crate::ProviderPrompt,
        native_commands: &[String]
    ) -> Result<ProviderInput, String> {
        ProviderInput::parse_command(
            prompt,
            "/new",
            false,
            native_commands,
            "Antigravity slash commands do not accept file attachments."
        )
    }

    fn run_history(
        &self,
        ctx: HistoryLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let command = Self::launch_command(&ctx.executable, &std::env::temp_dir())?;
            crate::adapter_support::run_stdio_until_shutdown(
                command,
                ctx.proxy.as_deref(),
                ctx.shutdown,
                |stdin, stdout| super::history::run(stdout, stdin, ctx.commands, ctx.events)
            )
            .await
        })
    }

    fn run_session(
        &self,
        ctx: SessionLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let launch_dir = ctx
                .initial
                .as_ref()
                .map(|locator| locator.directory.as_path())
                .unwrap_or(ctx.directory.as_path());
            let command = Self::launch_command(&ctx.executable, launch_dir)?;
            crate::adapter_support::run_stdio_process(
                command,
                ctx.proxy.as_deref(),
                |stdin, stdout| {
                    super::session::run(
                        stdout,
                        stdin,
                        ctx.directory,
                        ctx.initial,
                        ctx.commands,
                        ctx.events,
                        ctx.shutdown
                    )
                }
            )
            .await
        })
    }
}

#[cfg(test)]
#[path = "../../tests/antigravity/AntigravityAdapter.rs"]
mod tests;
