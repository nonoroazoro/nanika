use super::ConversationAdmission;

/// Route-scoped interaction state bound to a live navigation stack entry.
pub(crate) enum RouteState {
    Standard,
    Conversation(ConversationAdmission)
}
