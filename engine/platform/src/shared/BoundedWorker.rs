use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::JoinHandle;

use crate::PlatformError;

/// Bounded single-worker queue that drains all already-admitted commands on drop.
pub(crate) struct BoundedWorker<C> {
    name: &'static str,
    commands: Option<SyncSender<C>>,
    thread: Option<JoinHandle<()>>
}

impl<C: Send + 'static> BoundedWorker<C> {
    pub(crate) fn spawn<F>(
        name: &'static str,
        thread_name: &str,
        capacity: usize,
        run: F
    ) -> Result<Self, PlatformError>
    where
        F: FnOnce(Receiver<C>) + Send + 'static
    {
        let (commands, receiver) = mpsc::sync_channel(capacity);
        let thread = std::thread::Builder::new()
            .name(thread_name.to_owned())
            .spawn(move || run(receiver))?;
        Ok(Self {
            name,
            commands: Some(commands),
            thread: Some(thread)
        })
    }

    pub(crate) fn send(&self, command: C) -> Result<(), PlatformError> {
        self.commands
            .as_ref()
            .ok_or(PlatformError::EventChannelClosed(self.name))?
            .send(command)
            .map_err(|_| PlatformError::EventChannelClosed(self.name))
    }

    pub(crate) fn try_send(&self, command: C) -> Result<(), PlatformError> {
        self.commands
            .as_ref()
            .ok_or(PlatformError::EventChannelClosed(self.name))?
            .try_send(command)
            .map_err(|error| match error {
                TrySendError::Full(_) => PlatformError::QueueFull(self.name),
                TrySendError::Disconnected(_) => PlatformError::EventChannelClosed(self.name)
            })
    }
}

impl<C> BoundedWorker<C> {
    pub(crate) fn stop(&mut self) {
        self.commands.take();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!(worker = self.name, "worker thread panicked during shutdown");
        }
    }
}

impl<C> Drop for BoundedWorker<C> {
    fn drop(&mut self) {
        self.stop();
    }
}
