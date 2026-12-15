use crate::session::{SessionCommand, SessionEvent, SessionLocator};

/// Owned launch parameters passed to [`crate::ProviderAdapter::run_session`].
pub struct SessionLaunchContext {
    pub executable: nanika_platform::ResolvedExecutable,
    pub proxy: Option<String>,
    pub directory: std::path::PathBuf,
    pub initial: Option<SessionLocator>,
    pub commands: futures_channel::mpsc::Receiver<SessionCommand>,
    pub events: Box<dyn Fn(SessionEvent) -> std::io::Result<()> + Send>,
    pub shutdown: futures_channel::oneshot::Receiver<()>
}
