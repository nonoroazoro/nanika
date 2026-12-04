use nanika_extension_chat::session::SessionCommand;

pub(crate) enum SendCommandError {
    Full(SessionCommand),
    Disconnected(SessionCommand, String)
}
