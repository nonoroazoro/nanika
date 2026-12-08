use std::fmt;
use std::sync::{Arc, mpsc};

/// Delivers one background text read and wakes any waiting caller on reply or drop.
pub(crate) struct TextReadSender {
    _sender: Option<mpsc::Sender<Result<nanika_protocol::SourceChunk, crate::OperationError>>>,
    _wake: Option<Arc<dyn Fn() + Send + Sync>>
}

impl TextReadSender {
    pub(crate) fn new(
        sender: mpsc::Sender<Result<nanika_protocol::SourceChunk, crate::OperationError>>,
        wake: Option<Arc<dyn Fn() + Send + Sync>>
    ) -> Self {
        Self {
            _sender: Some(sender),
            _wake: wake
        }
    }

    pub(crate) fn send(
        mut self,
        result: Result<nanika_protocol::SourceChunk, crate::OperationError>
    ) {
        if let Some(sender) = self._sender.take() {
            let _ = sender.send(result);
        }
        if let Some(wake) = self._wake.take() {
            wake();
        }
    }
}

impl fmt::Debug for TextReadSender {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TextReadSender")
            .field("has_wake", &self._wake.is_some())
            .finish()
    }
}

impl Drop for TextReadSender {
    fn drop(&mut self) {
        // Disconnect the channel before waking so a waiter observes Disconnected immediately.
        drop(self._sender.take());
        if let Some(wake) = self._wake.take() {
            wake();
        }
    }
}
