/// Commands admitted by the conversation owner. Hiding presentation sends no command.
pub enum SessionCommand {
    SetModel {
        config: String,
        value: String
    },
    Prompt {
        submission: u32,
        text: crate::ProviderPrompt
    },
    History {
        query: String,
        cursor: Option<String>
    },
    Load {
        session: String,
        directory: std::path::PathBuf
    },
    Rename {
        submission: u32,
        title: String
    },
    SetMode {
        mode: String
    },
    New {
        directory: std::path::PathBuf
    },
    Stop
}

impl SessionCommand {
    pub fn is_read_only(&self) -> bool {
        matches!(self, Self::History { .. })
    }
}
