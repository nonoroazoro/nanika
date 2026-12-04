/// Presentation retained independently from the worker that owns accepted CLI work.
pub(crate) struct RetainedConversation {
    pub conversation: crate::chat_conversation::ChatConversation,
    pub selected: Option<nanika_extension_chat::SavedProviderSession>,
    pub start: Option<crate::pending_session_start::PendingSessionStart>,
    pub retiring: bool,
    pub closed: bool
}
