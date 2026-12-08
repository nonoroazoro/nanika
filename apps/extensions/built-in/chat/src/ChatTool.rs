use nanika_extension_chat::ProviderToolStatus;

/// Execution status belongs to the native message; interruption never fabricates completion.
pub(crate) struct ChatTool {
    pub status: ProviderToolStatus,
    pub interrupted: bool
}

impl ChatTool {
    pub(crate) fn is_interrupted(&self) -> bool {
        self.interrupted
            && matches!(
                self.status,
                ProviderToolStatus::Pending | ProviderToolStatus::InProgress
            )
    }

    pub(crate) fn label(&self) -> nanika_protocol::LocalizedText {
        if self.is_interrupted() {
            return nanika_protocol::message("tool-interrupted", []);
        }
        nanika_protocol::message(
            match self.status {
                ProviderToolStatus::Pending => "tool-pending",
                ProviderToolStatus::InProgress => "tool-running",
                ProviderToolStatus::Completed => "tool-completed",
                ProviderToolStatus::Failed => "tool-failed"
            },
            []
        )
    }
}
