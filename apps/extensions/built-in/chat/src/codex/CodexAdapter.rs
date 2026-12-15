use crate::{
    HistoryLaunchContext, ProviderAdapter, ProviderCapabilities, ProviderInput,
    SessionLaunchContext, adapter_support
};
use nanika_platform::ResolvedExecutable;
use std::{future::Future, io, path::Path, pin::Pin, process::Command};

/// Codex app-server implementation. Slash spelling belongs here, not in the shared view.
pub struct CodexAdapter;

impl CodexAdapter {
    /// Builds the process command for spawning `codex app-server --stdio` in `directory`.
    pub fn launch_command(
        executable: &ResolvedExecutable,
        directory: &Path
    ) -> io::Result<Command> {
        let mut command = adapter_support::base_launch_command(executable, directory)?;
        command.args(["app-server", "--stdio"]);
        Ok(command)
    }
}

impl ProviderAdapter for CodexAdapter {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::full()
    }
    fn explain_error(&self, error: &str) -> Option<nanika_protocol::LocalizedText> {
        let thread = error
            .strip_prefix("thread ")?
            .strip_suffix(" already has an active writer")?;
        // Match the native diagnostic narrowly. Similar wording in arbitrary tool output is not a diagnosis.
        if thread.len() != 36
            || !thread.chars().enumerate().all(|(index, character)| {
                if [8, 13, 18, 23].contains(&index) {
                    character == '-'
                } else {
                    character.is_ascii_hexdigit()
                }
            })
        {
            return None;
        }
        Some(nanika_protocol::message("conversation-thread-in-use", []))
    }

    fn model_group(&self, value: &str) -> Option<String> {
        let value = value.to_ascii_lowercase();
        let version: String = value
            .strip_prefix("gpt-")?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        (!version.is_empty()).then(|| format!("GPT-{version}"))
    }

    fn sign_in_hint(&self) -> nanika_protocol::LocalizedText {
        nanika_protocol::message("context-codex-sign-in-required", [])
    }

    fn data_root(&self) -> io::Result<std::path::PathBuf> {
        std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().join(".codex")))
            .filter(|root| root.is_absolute())
            .ok_or_else(|| io::Error::other("Codex data root is unavailable."))
    }

    fn completions(&self) -> Vec<String> {
        ["/rename ", "/permissions", "/new", "/resume"]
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
            true,
            native_commands,
            "Codex slash commands do not accept file attachments."
        )
    }

    fn run_history(
        &self,
        ctx: HistoryLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let command = Self::launch_command(&ctx.executable, &std::env::temp_dir())?;
            adapter_support::run_stdio_until_shutdown(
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
            let command = Self::launch_command(&ctx.executable, &ctx.directory)?;
            adapter_support::run_stdio_until_shutdown(
                command,
                ctx.proxy.as_deref(),
                ctx.shutdown,
                |stdin, stdout| {
                    super::run_session(
                        stdout,
                        stdin,
                        ctx.directory,
                        ctx.initial,
                        ctx.commands,
                        ctx.events
                    )
                }
            )
            .await
        })
    }
}

#[cfg(test)]
#[path = "../../tests/codex/CodexAdapter.rs"]
mod tests;
