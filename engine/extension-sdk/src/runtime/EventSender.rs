use std::sync::mpsc;

use crate::runtime::_RuntimeInput;

/// Bounded sender allowing background extension workers to wake the runtime loop.
pub struct EventSender<E> {
    pub(crate) _sender: mpsc::SyncSender<_RuntimeInput<E>>
}

impl<E> Clone for EventSender<E> {
    fn clone(&self) -> Self {
        Self {
            _sender: self._sender.clone()
        }
    }
}

impl<E> EventSender<E> {
    /// Sends a background worker event to the runtime loop, returning `Err(event)` if closed.
    pub fn send(&self, event: E) -> Result<(), E> {
        self._sender
            .send(_RuntimeInput::Extension(event))
            .map_err(|error| match error.0 {
                _RuntimeInput::Extension(event) => event,
                _ => unreachable!("only extension events are sent through EventSender")
            })
    }

    pub(crate) fn _into_raw(self) -> mpsc::SyncSender<_RuntimeInput<E>> {
        self._sender
    }
}
