use nanika_extension_chat::ProviderInstallation;
use nanika_protocol::Message;

pub(crate) enum ChatEvent {
    Session {
        owner: u64,
        event: Box<nanika_extension_chat::session::SessionEvent>
    },
    SessionClosed {
        owner: u64,
        error: Option<String>
    },
    Input(Result<Option<Box<Message>>, nanika_protocol::FrameError>),
    Discovered {
        ticket: u64,
        result: std::io::Result<Vec<ProviderInstallation>>
    }
}
