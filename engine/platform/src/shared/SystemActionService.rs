use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use nanika_protocol::{HostServiceResponse, SystemAction};

use crate::{BoundedWorker, PlatformError, ProcessLauncher};

/// Lazy owner of blocking OS operations. Dropping it drains all admitted work.
pub struct SystemActionService {
    worker: BoundedWorker<SystemAction>
}

impl SystemActionService {
    pub fn spawn(launcher: Arc<ProcessLauncher>) -> Result<Self, PlatformError> {
        Self::_spawn(crate::adapter::system_action::executor(launcher)?)
    }

    pub fn submit(
        &self,
        action: SystemAction
    ) -> Result<Receiver<Result<HostServiceResponse, String>>, PlatformError> {
        let (response, receiver) = mpsc::sync_channel(1);
        self.worker.try_send(action).map_err(|error| match error {
            PlatformError::QueueFull(_) => PlatformError::Message(
                "System service is busy. The action was not accepted.".to_owned()
            ),
            PlatformError::EventChannelClosed(_) => PlatformError::Message(
                "System service is unavailable. The action was not accepted.".to_owned()
            ),
            other => other
        })?;
        // Receipt means host ownership, never successful OS execution.
        let _ = response.send(Ok(HostServiceResponse::SystemActionSubmitted));
        Ok(receiver)
    }

    fn _spawn(
        execute: impl Fn(SystemAction) -> Result<(), String> + Send + 'static
    ) -> Result<Self, PlatformError> {
        let worker = BoundedWorker::spawn("system", "nanika-system-owner", 16, move |receiver| {
            while let Ok(action) = receiver.recv() {
                // Native calls can block, but they never hold the launcher open.
                if let Err(error) = execute(action) {
                    tracing::warn!(?action, %error, "system command dispatch failed");
                }
            }
        })?;
        Ok(Self { worker })
    }
}

#[cfg(test)]
#[path = "../../tests/shared/SystemActionService.rs"]
mod tests;
