use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::JoinHandle;

use nanika_protocol::{HostServiceResponse, LaunchDescriptor};

use crate::adapter::process_launcher::{Notifier, run as run_owner};
use crate::{LauncherCommand, PlatformError};

/// Single owner for processes requested through the host service boundary.
pub struct ProcessLauncher {
    commands: Option<SyncSender<LauncherCommand>>,
    thread: Option<JoinHandle<()>>,
    notifier: Arc<Notifier>
}

impl ProcessLauncher {
    pub fn spawn() -> Result<Self, PlatformError> {
        let (commands, receiver) = mpsc::sync_channel(16);
        let notifier = Notifier::create()?;
        let owner_notifier = Arc::clone(&notifier);
        let thread = std::thread::Builder::new()
            .name("nanika-process-launcher".to_owned())
            .spawn(move || run_owner(receiver, owner_notifier))?;
        Ok(Self {
            commands: Some(commands),
            thread: Some(thread),
            notifier
        })
    }

    pub fn submit(
        &self,
        descriptor: LaunchDescriptor
    ) -> Result<Receiver<Result<HostServiceResponse, String>>, PlatformError> {
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .as_ref()
            .ok_or(PlatformError::EventChannelClosed("process launcher"))?
            .send(LauncherCommand::Launch {
                descriptor,
                response
            })
            .map_err(|_| PlatformError::EventChannelClosed("process launcher"))?;
        if let Err(error) = self.notifier.wake() {
            tracing::error!(%error, "could not wake launcher after admission; retain the accepted receipt");
        }
        Ok(result)
    }

    pub fn launch(&self, descriptor: LaunchDescriptor) -> Result<(), PlatformError> {
        self.submit(descriptor)?
            .recv()
            .map_err(|_| PlatformError::EventChannelClosed("process launcher"))?
            .map_err(PlatformError::Message)?;
        Ok(())
    }

    pub fn reveal(
        &self,
        path: String
    ) -> Result<Receiver<Result<HostServiceResponse, String>>, PlatformError> {
        let target = std::path::Path::new(&path);
        if !target.is_absolute() || path.len() > 32768 || path.contains('\0') {
            return Err(PlatformError::Message("invalid reveal path".to_owned()));
        }
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .as_ref()
            .ok_or(PlatformError::EventChannelClosed("process launcher"))?
            .send(LauncherCommand::Reveal { path, response })
            .map_err(|_| PlatformError::EventChannelClosed("process launcher"))?;
        if let Err(error) = self.notifier.wake() {
            tracing::error!(%error, "could not wake launcher after admission; retain the accepted receipt");
        }
        Ok(result)
    }

    fn _stop(&mut self) {
        // Closing admission wakes/drains the owner without abandoning queued effects.
        self.commands.take();
        if let Err(error) = self.notifier.wake() {
            tracing::error!(%error, "failed to wake process launcher for shutdown");
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("process launcher thread panicked during shutdown");
        }
    }
}

impl Drop for ProcessLauncher {
    fn drop(&mut self) {
        self._stop();
    }
}
