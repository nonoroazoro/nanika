use std::{io, path::PathBuf, thread::JoinHandle};

use nanika_extension_chat::session::{SessionCommand, SessionLocator};
use nanika_extension_chat::{HistoryLaunchContext, Provider, SessionLaunchContext};
use nanika_extension_sdk::EventSender;

use crate::chat_event::ChatEvent;

pub(crate) enum SendCommandError {
    Full(SessionCommand),
    Disconnected(SessionCommand, String)
}

/// Process ownership outlives every presentation route. Only explicit shutdown drops this owner.
pub(crate) struct SessionWorker {
    _workspace_root: PathBuf,
    _directory: PathBuf,
    _commands: futures_channel::mpsc::Sender<SessionCommand>,
    _close: Option<futures_channel::oneshot::Sender<()>>,
    _thread: Option<JoinHandle<()>>
}

impl SessionWorker {
    #[expect(
        clippy::too_many_arguments,
        reason = "Explicitly passes workspace root and runtime context to the session worker thread"
    )]
    pub(crate) fn start(
        owner: u64,
        provider: Provider,
        executable: nanika_platform::ResolvedExecutable,
        proxy: Option<String>,
        workspace_root: PathBuf,
        directory: PathBuf,
        initial_session: Option<SessionLocator>,
        output: EventSender<ChatEvent>
    ) -> io::Result<Self> {
        let (commands, input) = futures_channel::mpsc::channel(32);
        let (close, shutdown) = futures_channel::oneshot::channel();
        let working_directory = directory.clone();
        let worker_workspace_root = workspace_root.clone();
        let thread = std::thread::Builder::new()
            .name(format!("chat-{}", provider.id()))
            .spawn(move || {
                let error = _worker_error(|| -> Result<(), Box<dyn std::error::Error>> {
                    crate::workspace_directory::restore(&worker_workspace_root, &directory)?;
                    let updates = output.clone();
                    let adapter = provider.adapter();
                    let ctx = SessionLaunchContext {
                        executable,
                        proxy,
                        directory,
                        initial: initial_session,
                        commands: input,
                        events: Box::new(move |event| {
                            updates
                                .send(ChatEvent::Session {
                                    owner,
                                    event: Box::new(event)
                                })
                                .map_err(|_| {
                                    io::Error::new(
                                        io::ErrorKind::BrokenPipe,
                                        "Chat event receiver closed"
                                    )
                                })
                        }),
                        shutdown
                    };
                    futures_lite::future::block_on(adapter.run_session(ctx))?;
                    Ok(())
                });
                let _ = output.send(ChatEvent::SessionClosed { owner, error });
            })?;
        Ok(Self {
            _workspace_root: workspace_root,
            _directory: working_directory,
            _commands: commands,
            _close: Some(close),
            _thread: Some(thread)
        })
    }

    pub(crate) fn start_history(
        provider: Provider,
        executable: nanika_platform::ResolvedExecutable,
        proxy: Option<String>,
        output: EventSender<ChatEvent>
    ) -> io::Result<Self> {
        let (commands, input) = futures_channel::mpsc::channel(32);
        let (close, shutdown) = futures_channel::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name(format!("chat-{}-history", provider.id()))
            .spawn(move || {
                let error = _worker_error(|| -> Result<(), Box<dyn std::error::Error>> {
                    let updates = output.clone();
                    let adapter = provider.adapter();
                    let ctx = HistoryLaunchContext {
                        executable,
                        proxy,
                        commands: input,
                        events: Box::new(move |event| {
                            updates
                                .send(ChatEvent::History {
                                    event: Box::new(event)
                                })
                                .map_err(|_| {
                                    io::Error::new(
                                        io::ErrorKind::BrokenPipe,
                                        "Chat event receiver closed"
                                    )
                                })
                        }),
                        shutdown
                    };
                    futures_lite::future::block_on(adapter.run_history(ctx))?;
                    Ok(())
                });
                let _ = output.send(ChatEvent::HistoryClosed { error });
            })?;
        Ok(Self {
            _workspace_root: std::env::temp_dir(),
            _directory: std::env::temp_dir(),
            _commands: commands,
            _close: Some(close),
            _thread: Some(thread)
        })
    }

    pub(crate) fn send(&mut self, command: SessionCommand) -> Result<(), SendCommandError> {
        if matches!(
            command,
            SessionCommand::Prompt { .. } | SessionCommand::Rename { .. }
        ) && let Err(error) =
            crate::workspace_directory::restore(&self._workspace_root, &self._directory)
        {
            return Err(SendCommandError::Disconnected(command, error.to_string()));
        }
        self._commands.try_send(command).map_err(|error| {
            if error.is_full() {
                SendCommandError::Full(error.into_inner())
            } else {
                SendCommandError::Disconnected(
                    error.into_inner(),
                    "Provider command transport disconnected. Try this operation again.".into()
                )
            }
        })
    }

    pub(crate) fn close(&mut self) {
        if let Some(close) = self._close.take() {
            let _ = close.send(());
        }
    }
}

impl Drop for SessionWorker {
    fn drop(&mut self) {
        self.close();
        if let Some(thread) = self._thread.take() {
            let _ = thread.join();
        }
    }
}

// A provider owns its resources inside this unwind boundary. After a panic it is
// discarded, never reused, and the event loop still receives a terminal result.
fn _worker_error(run: impl FnOnce() -> Result<(), Box<dyn std::error::Error>>) -> Option<String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(result) => result.err().map(|error| error.to_string()),
        Err(payload) => {
            let detail = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("unknown panic");
            Some(format!("Agent worker failed unexpectedly: {detail}"))
        }
    }
}

#[cfg(test)]
#[path = "../tests/SessionWorker.rs"]
mod tests;
