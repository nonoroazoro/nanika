use crate::session::{SessionCommand, SessionEvent, SessionLocator};
use futures_lite::io::{AsyncRead, AsyncWrite};

/// An owned native transport. The worker retains process lifetime and session result routing.
pub struct ProviderSession {
    pub reader: Box<dyn AsyncRead + Unpin>,
    pub writer: Box<dyn AsyncWrite + Unpin>,
    pub directory: std::path::PathBuf,
    pub initial: Option<SessionLocator>,
    pub commands: futures_channel::mpsc::Receiver<SessionCommand>,
    pub events: Box<dyn Fn(SessionEvent) -> std::io::Result<()>>
}
