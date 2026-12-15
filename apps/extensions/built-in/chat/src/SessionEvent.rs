use nanika_extension_chat::{ProviderSessionSnapshot, ProviderTurnOutcome};

/// Native results stay in memory and are translated into bounded host publications.
pub enum SessionEvent {
    Message {
        session: String,
        message: crate::ProviderMessage,
        append: bool
    },
    TurnTiming {
        session: String,
        turn_id: String,
        duration_ms: Option<u64>
    },
    /// The CLI admitted a turn for this native thread.
    Resumable {
        locator: crate::session::SessionLocator
    },
    Draft {
        directory: std::path::PathBuf,
        reset: bool
    },
    DraftConfigured {
        config: Vec<nanika_extension_chat::ProviderSelect>,
        modes: Option<nanika_extension_chat::ProviderModes>,
        metadata: Vec<nanika_protocol::ViewMetadata>
    },
    Commands(Vec<String>),
    Configured {
        session: String,
        config: Vec<nanika_extension_chat::ProviderSelect>,
        modes: Option<nanika_extension_chat::ProviderModes>,
        metadata: Vec<nanika_protocol::ViewMetadata>,
        pending: bool
    },
    Account(std::io::Result<crate::ProviderAccount>),
    Renamed {
        submission: u32,
        title: String,
        result: std::io::Result<()>
    },
    History(std::io::Result<Box<nanika_extension_chat::ProviderHistoryPage>>),
    Loading {
        session: String
    },
    Loaded {
        session: String,
        directory: std::path::PathBuf,
        metadata: Vec<nanika_protocol::ViewMetadata>,
        result: std::io::Result<Box<nanika_extension_chat::ProviderSessionSnapshot>>
    },
    Failed {
        operation: &'static str,
        error: String
    },
    Permission {
        description: nanika_protocol::LocalizedText,
        labels: Vec<nanika_protocol::LocalizedText>,
        native_id: String,
        request: Box<nanika_extension_chat::ProviderPermission>,
        responder: crate::PermissionResponder
    },
    PermissionResolved {
        native_id: String
    },
    Created(
        Box<ProviderSessionSnapshot>,
        std::path::PathBuf,
        Vec<nanika_protocol::ViewMetadata>
    ),
    /// Creation was acknowledged, but setup failed before any turn was admitted.
    /// Keep the CLI identity in memory; it is not yet a resumable history entry.
    CreationIncomplete {
        locator: crate::session::SessionLocator,
        error: String
    },
    Title {
        session: String,
        title: Option<String>
    },
    TurnStarted,
    TurnFinished {
        result: std::io::Result<ProviderTurnOutcome>
    },
    Finished {
        submission: u32,
        result: std::io::Result<ProviderTurnOutcome>
    },
    Steered {
        submission: u32,
        result: std::io::Result<()>
    },
    Rejected {
        submission: u32,
        reason: &'static str
    }
}

impl SessionEvent {
    /// Returns failure text carried directly by transport, turn, or command events.
    pub fn error_text(&self) -> Option<String> {
        match self {
            Self::Failed { error, .. } | Self::CreationIncomplete { error, .. } => {
                Some(error.clone())
            }
            Self::Finished {
                result: Err(error), ..
            }
            | Self::TurnFinished { result: Err(error) }
            | Self::Steered {
                result: Err(error), ..
            }
            | Self::Loaded {
                result: Err(error), ..
            }
            | Self::Renamed {
                result: Err(error), ..
            }
            | Self::Account(Err(error)) => Some(error.to_string()),
            Self::Rejected { reason, .. } => Some((*reason).into()),
            _ => None
        }
    }
}
