/// Provider syntax translated into semantic conversation input, never another provider's syntax.
#[derive(Debug, PartialEq, Eq)]
pub enum ProviderInput {
    Prompt(crate::ProviderPrompt),
    Rename(String),
    New,
    History,
    Permissions
}

impl ProviderInput {
    /// Parses standard `/<new>`, `/resume`, `/permissions`, optional `/rename`, or native slash commands.
    pub fn parse_command(
        prompt: &crate::ProviderPrompt,
        new_command: &str,
        supports_rename: bool,
        native_commands: &[String],
        attachment_error: &str
    ) -> Result<Self, String> {
        let starts_command = matches!(
            prompt.parts.first(),
            Some(nanika_protocol::ConversationPromptPart::Text { text }) if text.starts_with('/')
        );
        if !starts_command {
            return Ok(Self::Prompt(prompt.clone()));
        }
        if prompt
            .parts
            .iter()
            .any(|part| matches!(part, nanika_protocol::ConversationPromptPart::File { .. }))
        {
            return Err(attachment_error.into());
        }
        let text = prompt.text();
        let (command, arguments) = text
            .trim()
            .split_once(char::is_whitespace)
            .map(|(command, arguments)| (command, arguments.trim()))
            .unwrap_or((text.trim(), ""));
        match (command, arguments) {
            (cmd, "") if cmd == new_command => Ok(Self::New),
            ("/resume", "") => Ok(Self::History),
            ("/permissions", "") => Ok(Self::Permissions),
            ("/rename", title)
                if supports_rename
                    && !title.is_empty()
                    && title.chars().count() <= 256
                    && !title.chars().any(char::is_control) =>
            {
                Ok(Self::Rename(title.into()))
            }
            ("/rename", _) if supports_rename => {
                Err("Provide a conversation title after /rename (up to 256 characters).".into())
            }
            (cmd, _) if cmd == new_command || cmd == "/resume" || cmd == "/permissions" => {
                Err("This command does not accept arguments.".into())
            }
            _ if native_commands.iter().any(|entry| {
                let candidate = entry
                    .trim_end()
                    .split_once(char::is_whitespace)
                    .map(|(head, _)| head)
                    .unwrap_or(entry.trim_end());
                candidate == command
            }) =>
            {
                Ok(Self::Prompt(prompt.clone()))
            }
            _ => Err("This command is not available through the current CLI connection.".into())
        }
    }
}
