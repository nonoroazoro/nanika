use crate::chat_event::ChatEvent;
use nanika_extension_chat::session::{AgentProcess, SessionCommand};
use std::{io, path::PathBuf, sync::mpsc::SyncSender, thread::JoinHandle};

/// Process ownership outlives every presentation route. Only explicit shutdown drops this owner.
pub(crate) struct SessionWorker {
    _directory: PathBuf,
    _commands: futures_channel::mpsc::Sender<SessionCommand>,
    _close: Option<futures_channel::oneshot::Sender<()>>,
    _thread: Option<JoinHandle<()>>
}

impl SessionWorker {
    pub(crate) fn start(
        owner: u64,
        provider: nanika_extension_chat::Provider,
        executable: nanika_platform::ResolvedExecutable,
        directory: PathBuf,
        initial_session: Option<nanika_extension_chat::session::SessionLocator>,
        output: SyncSender<ChatEvent>
    ) -> io::Result<Self> {
        Self::_start(
            owner,
            provider,
            executable,
            directory,
            initial_session,
            output,
            false
        )
    }

    pub(crate) fn start_history(
        provider: nanika_extension_chat::Provider,
        executable: nanika_platform::ResolvedExecutable,
        directory: PathBuf,
        output: SyncSender<ChatEvent>
    ) -> io::Result<Self> {
        Self::_start(
            u64::MAX,
            provider,
            executable,
            directory,
            None,
            output,
            true
        )
    }

    fn _start(
        owner: u64,
        provider: nanika_extension_chat::Provider,
        executable: nanika_platform::ResolvedExecutable,
        directory: PathBuf,
        initial_session: Option<nanika_extension_chat::session::SessionLocator>,
        output: SyncSender<ChatEvent>,
        history: bool
    ) -> io::Result<Self> {
        let (commands, input) = futures_channel::mpsc::channel(32);
        let (close, closed) = futures_channel::oneshot::channel();
        let working_directory = directory.clone();
        let thread = std::thread::Builder::new()
            .name(format!("chat-{}", provider.id()))
            .spawn(move || {
                let error = _worker_error(|| -> Result<(), Box<dyn std::error::Error>> {
                    crate::default_directory::restore(&std::env::temp_dir(), &directory)?;
                    let command =
                        nanika_extension_chat::provider_command(provider, &executable, &directory)?;
                    let mut process = AgentProcess::spawn(command)?;
                    let (stdin, stdout) = process.take_stdio()?;
                    let updates = output.clone();
                    let transport = nanika_extension_chat::ProviderSession {
                        reader: Box::new(stdout),
                        writer: Box::new(stdin),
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
                                    std::io::Error::new(
                                        std::io::ErrorKind::BrokenPipe,
                                        "Chat event receiver closed"
                                    )
                                })
                        })
                    };
                    let adapter = provider.adapter()?;
                    let task = if history {
                        adapter.run_history(transport)
                    } else {
                        adapter.run(transport)
                    };
                    let result =
                        futures_lite::future::block_on(futures_lite::future::race(task, async {
                            let _ = closed.await;
                            Ok(())
                        }));
                    process.close()?;
                    result?;
                    Ok(())
                });
                let _ = output.send(ChatEvent::SessionClosed { owner, error });
            })?;
        Ok(Self {
            _directory: working_directory,
            _commands: commands,
            _close: Some(close),
            _thread: Some(thread)
        })
    }

    pub(crate) fn send(
        &mut self,
        command: SessionCommand
    ) -> Result<(), crate::send_command_error::SendCommandError> {
        if matches!(
            command,
            SessionCommand::Prompt { .. } | SessionCommand::Rename { .. }
        ) && let Err(error) =
            crate::default_directory::restore(&std::env::temp_dir(), &self._directory)
        {
            return Err(crate::send_command_error::SendCommandError::Disconnected(
                command,
                error.to_string()
            ));
        }
        self._commands.try_send(command).map_err(|error| {
            if error.is_full() {
                crate::send_command_error::SendCommandError::Full(error.into_inner())
            } else {
                crate::send_command_error::SendCommandError::Disconnected(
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
