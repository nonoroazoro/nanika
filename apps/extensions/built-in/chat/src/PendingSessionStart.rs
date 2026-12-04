/// Startup requirements owned by a conversation, including before executable discovery finishes.
pub(crate) struct PendingSessionStart {
    pub executable: Option<nanika_platform::ResolvedExecutable>,
    pub initial: Option<nanika_extension_chat::session::SessionLocator>,
    pub restore_saved: bool
}
