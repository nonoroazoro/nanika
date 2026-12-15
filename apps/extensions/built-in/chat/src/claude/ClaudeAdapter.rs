use crate::{
    HistoryLaunchContext, ProviderAdapter, ProviderCapabilities, ProviderInput,
    SessionLaunchContext
};
use nanika_platform::ResolvedExecutable;
use std::{
    future::Future,
    io,
    path::Path,
    pin::Pin,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering}
    }
};

/// Claude Code `stream-json` stdio adapter.
pub struct ClaudeAdapter;

impl ClaudeAdapter {
    /// Builds the process command for spawning interactive headless `claude` in `directory`.
    pub fn launch_command(
        executable: &ResolvedExecutable,
        directory: &Path,
        resume: Option<&str>
    ) -> io::Result<Command> {
        let mut command = crate::adapter_support::base_launch_command(executable, directory)?;
        command.args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-prompt-tool",
            "stdio",
            "--allow-dangerously-skip-permissions"
        ]);
        if let Some(session_id) = resume {
            if !super::protocol::is_valid_session_id(session_id) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid Claude Code session identifier"
                ));
            }
            command.args(["--resume", session_id]);
        }
        Ok(command)
    }
}

impl ClaudeAdapter {
    pub(super) fn is_auth_error(error: &str) -> bool {
        let lower = error.to_ascii_lowercase();
        lower.contains("not logged in")
            || lower.contains("please run /login")
            || lower.contains("claude auth login")
            || lower.contains("authentication_error")
    }
}

impl ProviderAdapter for ClaudeAdapter {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            history: true,
            rename: false,
            modes: true,
            models: true
        }
    }

    fn explain_error(&self, error: &str) -> Option<nanika_protocol::LocalizedText> {
        Self::is_auth_error(error).then(|| self.sign_in_hint())
    }

    fn model_group(&self, value: &str) -> Option<String> {
        let lower = value.to_ascii_lowercase();
        if lower.contains("opus") {
            Some("Opus".into())
        } else if lower.contains("sonnet") {
            Some("Sonnet".into())
        } else if lower.contains("haiku") {
            Some("Haiku".into())
        } else if lower.contains("fable") {
            Some("Fable".into())
        } else {
            None
        }
    }

    fn sign_in_hint(&self) -> nanika_protocol::LocalizedText {
        nanika_protocol::message("context-claude-sign-in-required", [])
    }

    fn data_root(&self) -> io::Result<std::path::PathBuf> {
        std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().join(".claude")))
            .filter(|root| root.is_absolute())
            .ok_or_else(|| io::Error::other("Claude Code data root is unavailable."))
    }

    fn completions(&self) -> Vec<String> {
        ["/clear", "/resume", "/permissions"]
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
            "/clear",
            false,
            native_commands,
            "Claude Code slash commands do not accept file attachments."
        )
    }

    fn run_history(
        &self,
        ctx: HistoryLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let root = self.data_root()?;
            let cancel = Arc::new(AtomicBool::new(false));
            let signal = Arc::clone(&cancel);
            let task = super::history::run(&root, ctx.commands, ctx.events, cancel);
            futures_lite::future::race(task, async move {
                let _ = ctx.shutdown.await;
                signal.store(true, Ordering::Release);
                Ok(())
            })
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
            let resume_id = ctx
                .initial
                .as_ref()
                .map(|locator| locator.session_id.as_str());
            let command = Self::launch_command(&ctx.executable, launch_dir, resume_id)?;
            let data_root = self.data_root().ok();
            let cancel = Arc::new(AtomicBool::new(false));
            let signal = Arc::clone(&cancel);
            crate::adapter_support::run_stdio_process(
                command,
                ctx.proxy.as_deref(),
                move |stdin, stdout| async move {
                    let task = super::session::run(
                        stdout,
                        stdin,
                        super::session::ClaudeSessionLaunch {
                            directory: ctx.directory,
                            initial: ctx.initial,
                            data_root,
                            cancel
                        },
                        ctx.commands,
                        ctx.events
                    );
                    futures_lite::future::race(task, async move {
                        let _ = ctx.shutdown.await;
                        signal.store(true, Ordering::Release);
                        Ok(())
                    })
                    .await
                }
            )
            .await
        })
    }
}

#[cfg(test)]
#[path = "../../tests/claude/ClaudeAdapter.rs"]
mod tests;
