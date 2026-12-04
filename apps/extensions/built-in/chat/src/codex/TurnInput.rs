use super::CodexMessage;
use crate::session::SessionCommand;
use nanika_extension_chat::ProviderPermissionDecision;
use serde_json::Value;

pub(super) enum TurnInput {
    Wire(std::io::Result<CodexMessage>),
    Command(Option<SessionCommand>),
    Permission(Option<(Value, std::io::Result<ProviderPermissionDecision>)>),
    Timeout
}
