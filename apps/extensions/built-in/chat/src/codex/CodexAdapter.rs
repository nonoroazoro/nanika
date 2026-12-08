use crate::{
    HistoryLaunchContext, ProviderAdapter, ProviderCapabilities, ProviderInput,
    SessionLaunchContext, session::AgentProcess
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
        if !directory.is_absolute() || !directory.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "conversation directory must be an existing absolute directory"
            ));
        }
        let mut command = Command::new(&executable.candidate.launch_path);
        command
            .current_dir(directory)
            .env("PATH", &executable.search_path)
            .env("NO_COLOR", "1")
            .args(["app-server", "--stdio"]);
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

    fn mode_copy(
        &self,
        id: &str
    ) -> Option<(
        nanika_protocol::LocalizedText,
        nanika_protocol::LocalizedText
    )> {
        let (title, description) = match id {
            "read-only" => ("mode-read-only", "mode-read-only-description"),
            "workspace-write" => ("mode-workspace", "mode-workspace-description"),
            "danger-full-access" => ("mode-full-access", "mode-full-access-description"),
            "custom" => ("mode-custom", "mode-custom-description"),
            _ => return None
        };
        Some((
            nanika_protocol::message(title, []),
            nanika_protocol::message(description, [])
        ))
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

    fn parse_input(&self, prompt: &crate::ProviderPrompt) -> Result<ProviderInput, String> {
        let text = prompt.text();
        let starts_command = matches!(prompt.parts.first(), Some(nanika_protocol::ConversationPromptPart::Text { text }) if text.starts_with('/'));
        if !starts_command {
            return Ok(ProviderInput::Prompt(prompt.clone()));
        }
        if prompt
            .parts
            .iter()
            .any(|part| matches!(part, nanika_protocol::ConversationPromptPart::File { .. }))
        {
            return Err("Codex slash commands do not accept file attachments.".into());
        }
        let (command, arguments) = text
            .trim()
            .split_once(char::is_whitespace)
            .map(|(command, arguments)| (command, arguments.trim()))
            .unwrap_or((text.trim(), ""));
        match (command, arguments) {
            ("/new", "") => Ok(ProviderInput::New),
            ("/resume", "") => Ok(ProviderInput::History),
            ("/permissions", "") => Ok(ProviderInput::Permissions),
            ("/rename", title)
                if !title.is_empty()
                    && title.chars().count() <= 256
                    && !title.chars().any(char::is_control) =>
            {
                Ok(ProviderInput::Rename(title.into()))
            }
            ("/rename", _) => {
                Err("Provide a conversation title after /rename (up to 256 characters).".into())
            }
            _ => Err("This command is not available through the current CLI connection.".into())
        }
    }

    fn run_history(
        &self,
        ctx: HistoryLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let command = Self::launch_command(&ctx.executable, &std::env::temp_dir())?;
            let mut process = AgentProcess::spawn(command)?;
            let (stdin, stdout) = process.take_stdio()?;
            let task = super::history::run(stdout, stdin, ctx.commands, ctx.events);
            let result = futures_lite::future::race(task, async {
                let _ = ctx.shutdown.await;
                Ok(())
            })
            .await;
            process.close()?;
            result
        })
    }

    fn run_session(
        &self,
        ctx: SessionLaunchContext
    ) -> Pin<Box<dyn Future<Output = io::Result<()>> + '_>> {
        Box::pin(async move {
            let command = Self::launch_command(&ctx.executable, &ctx.directory)?;
            let mut process = AgentProcess::spawn(command)?;
            let (stdin, stdout) = process.take_stdio()?;
            let task = super::run_session(
                stdout,
                stdin,
                ctx.directory,
                ctx.initial,
                ctx.commands,
                ctx.events
            );
            let result = futures_lite::future::race(task, async {
                let _ = ctx.shutdown.await;
                Ok(())
            })
            .await;
            process.close()?;
            result
        })
    }
}

#[cfg(test)]
#[path = "../../tests/codex/CodexAdapter.rs"]
mod tests;
