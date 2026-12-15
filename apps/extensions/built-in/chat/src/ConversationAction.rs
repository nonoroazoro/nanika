/// Outbound route/process intent returned by conversation input handling without boolean flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationAction {
    None,
    SwitchProvider,
    UseDefaultDirectory,
    LoadSetupRecent,
    RetryConnection,
    RetryState
}
