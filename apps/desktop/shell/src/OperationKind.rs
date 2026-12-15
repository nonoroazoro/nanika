/// Categorizes admitted shell operations for quit observation and lifecycle diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationKind {
    SessionLifecycle,
    QuerySubmission,
    ViewInteraction,
    CandidateInvocation,
    TextRead,
    ConfigurationSave,
    ConfigurationAction,
    ExtensionLifecycle,
    ResourceRead,
    SettingsRead,
    SettingsOpen,
    SettingsAction,
    HostSettings,
    StartupRead,
    StartupWrite,
    ShortcutRecording,
    FilePick,
    LocalFileOpen
}

impl OperationKind {
    pub(crate) fn counts_as_active_work(self) -> bool {
        matches!(
            self,
            Self::ViewInteraction
                | Self::CandidateInvocation
                | Self::ConfigurationSave
                | Self::ConfigurationAction
                | Self::ExtensionLifecycle
                | Self::SettingsAction
                | Self::HostSettings
                | Self::StartupWrite
                | Self::FilePick
        )
    }
}
