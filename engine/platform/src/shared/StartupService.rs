use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use crate::{BoundedWorker, PlatformError, StartupCommand, StartupStatus};

/// Bounded owner for login startup status and mutations. Submission applies backpressure.
pub struct StartupService {
    worker: BoundedWorker<StartupCommand>
}

impl StartupService {
    pub fn spawn(executable: PathBuf) -> Result<Self, PlatformError> {
        let worker =
            BoundedWorker::spawn("startup", "nanika-startup-owner", 16, move |receiver| {
                while let Ok(command) = receiver.recv() {
                    match command {
                        StartupCommand::Query { response } => {
                            let _ = response.send(crate::startup_status(&executable));
                        }
                        StartupCommand::SetEnabled { enabled, response } => {
                            let _ = response.send(crate::set_startup_enabled(&executable, enabled));
                        }
                    }
                }
            })?;
        Ok(Self { worker })
    }

    pub fn query(&self) -> Result<Receiver<Result<StartupStatus, PlatformError>>, PlatformError> {
        let (response, receiver) = mpsc::sync_channel(1);
        self.worker.send(StartupCommand::Query { response })?;
        Ok(receiver)
    }

    pub fn set_enabled(
        &self,
        enabled: bool
    ) -> Result<Receiver<Result<StartupStatus, PlatformError>>, PlatformError> {
        let (response, receiver) = mpsc::sync_channel(1);
        self.worker
            .send(StartupCommand::SetEnabled { enabled, response })?;
        Ok(receiver)
    }

    pub fn shutdown(mut self) {
        self.worker.stop();
    }
}
