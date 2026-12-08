use nanika_protocol::{FrameError, Message, ProtocolError};

use crate::{EventSender, ProtocolSender};

/// Runtime context passed to [`crate::ExtensionHandler`] callbacks.
pub struct ExtensionContext<E> {
    _sender: ProtocolSender,
    _events: EventSender<E>,
    _exit_requested: bool
}

impl<E> ExtensionContext<E> {
    pub(crate) fn new(sender: ProtocolSender, events: EventSender<E>) -> Self {
        Self {
            _sender: sender,
            _events: events,
            _exit_requested: false
        }
    }

    /// Returns a cloneable sender for protocol frames written from background tasks.
    pub fn sender(&self) -> ProtocolSender {
        self._sender.clone()
    }

    /// Returns a cloneable bounded channel sender for posting background events back to the loop.
    pub fn event_sender(&self) -> EventSender<E> {
        self._events.clone()
    }

    /// Sends a framed protocol [`Message`] to the host.
    pub fn send(&self, message: &Message) -> Result<(), FrameError> {
        self._sender.send(message)
    }

    /// Sends a localized [`ProtocolError`] correlated to `request_id`.
    pub fn send_error(
        &self,
        request_id: Option<String>,
        code: &str,
        reference: &str,
        detail: Option<&str>
    ) -> Result<(), FrameError> {
        self._sender.send_error(request_id, code, reference, detail)
    }

    /// Sends an explicit [`ProtocolError`] correlated to `request_id`.
    pub fn send_protocol_error(
        &self,
        request_id: Option<String>,
        error: ProtocolError
    ) -> Result<(), FrameError> {
        self._sender.send_protocol_error(request_id, error)
    }

    /// Requests clean termination of the runtime loop after the current callback completes.
    pub fn request_exit(&mut self) {
        self._exit_requested = true;
    }

    pub(crate) fn _take_exit_requested(&mut self) -> bool {
        self._exit_requested
    }
}
