use crate::session::{SessionCommand, SessionEvent};

/// Owned launch parameters passed to [`crate::ProviderAdapter::run_history`].
pub struct HistoryLaunchContext {
    pub executable: nanika_platform::ResolvedExecutable,
    pub proxy: Option<String>,
    pub commands: futures_channel::mpsc::Receiver<SessionCommand>,
    pub events: Box<dyn Fn(SessionEvent) -> std::io::Result<()> + Send>,
    pub shutdown: futures_channel::oneshot::Receiver<()>
}
