use std::sync::mpsc::{self, RecvError, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use crate::runtime::_RuntimeInput;

/// Bounded receiver pairing with [`crate::EventSender`], primarily exposed for standalone worker tests.
pub struct EventReceiver<E> {
    pub(crate) _receiver: mpsc::Receiver<_RuntimeInput<E>>
}

impl<E> EventReceiver<E> {
    /// Receives the next extension event, blocking until one arrives or all senders drop.
    pub fn recv(&self) -> Result<E, RecvError> {
        loop {
            match self._receiver.recv()? {
                _RuntimeInput::Extension(event) => return Ok(event),
                _RuntimeInput::Protocol { .. }
                | _RuntimeInput::ProtocolClosed
                | _RuntimeInput::ProtocolError(_) => {}
            }
        }
    }

    /// Attempts to receive the next extension event without blocking.
    pub fn try_recv(&self) -> Result<E, TryRecvError> {
        loop {
            match self._receiver.try_recv()? {
                _RuntimeInput::Extension(event) => return Ok(event),
                _RuntimeInput::Protocol { .. }
                | _RuntimeInput::ProtocolClosed
                | _RuntimeInput::ProtocolError(_) => {}
            }
        }
    }

    /// Waits up to `timeout` for the next extension event.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<E, RecvTimeoutError> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            match self._receiver.recv_timeout(remaining)? {
                _RuntimeInput::Extension(event) => return Ok(event),
                _RuntimeInput::Protocol { .. }
                | _RuntimeInput::ProtocolClosed
                | _RuntimeInput::ProtocolError(_) => {}
            }
        }
    }

    pub(crate) fn _into_raw(self) -> mpsc::Receiver<_RuntimeInput<E>> {
        self._receiver
    }
}
