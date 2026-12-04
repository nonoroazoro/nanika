use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering}
};

use nanika_protocol::{FrameError, Message};

use crate::ExtensionStateConnectionPhase;

/// State dispatch belongs to the connection, not the foreground request loop.
#[derive(Default)]
pub(crate) struct ExtensionStateConnection {
    _disconnected: AtomicBool,
    _phase: Mutex<ExtensionStateConnectionPhase>
}

impl ExtensionStateConnection {
    pub(crate) fn attach(&self, dispatcher: crate::ExtensionStateDispatcher) {
        let mut phase = self
            ._phase
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // A child may exit before the process owner attaches its service.
        if self._disconnected.load(Ordering::Acquire) {
            dispatcher.connected.store(false, Ordering::Release);
            if matches!(&*phase, ExtensionStateConnectionPhase::Closing(_)) {
                *phase = ExtensionStateConnectionPhase::Closing(Some(dispatcher.connected));
                return;
            }
        }
        if let ExtensionStateConnectionPhase::Closing(_) = &*phase {
            *phase = ExtensionStateConnectionPhase::Closing(Some(dispatcher.connected));
            return;
        }
        *phase = ExtensionStateConnectionPhase::Open(Box::new(dispatcher));
    }

    /// Consume independent state requests; forward ordinary frames and terminal errors.
    pub(crate) fn dispatch(
        &self,
        frame: Result<Option<Message>, FrameError>
    ) -> Option<Result<Option<Message>, FrameError>> {
        let frame = match frame {
            Ok(Some(Message::StateRequest {
                request_id,
                request
            })) => {
                let result = {
                    let phase = self
                        ._phase
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    match &*phase {
                        ExtensionStateConnectionPhase::Open(dispatcher) => {
                            dispatcher.dispatch(request_id, request)
                        }
                        ExtensionStateConnectionPhase::Closing(_) => Ok(()),
                        ExtensionStateConnectionPhase::Uninitialized => {
                            Err("state service is not initialized".to_owned())
                        }
                    }
                };
                match result {
                    Ok(()) => return None,
                    Err(error) => Err(FrameError::Json(error))
                }
            }
            frame => frame
        };
        if !matches!(frame, Ok(Some(_))) {
            self.disconnect();
        }
        Some(frame)
    }

    pub(crate) fn disconnect(&self) {
        self._disconnected.store(true, Ordering::Release);
        match &mut *self
            ._phase
            .lock()
            .unwrap_or_else(|error| error.into_inner())
        {
            ExtensionStateConnectionPhase::Open(dispatcher) => {
                dispatcher.connected.store(false, Ordering::Release);
            }
            ExtensionStateConnectionPhase::Closing(Some(connected)) => {
                connected.store(false, Ordering::Release);
            }
            ExtensionStateConnectionPhase::Closing(None)
            | ExtensionStateConnectionPhase::Uninitialized => {}
        }
    }

    /// Stop queue admission while allowing the worker to settle accepted writes.
    pub(crate) fn close(&self) {
        let mut phase = self
            ._phase
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let next = match std::mem::take(&mut *phase) {
            ExtensionStateConnectionPhase::Open(dispatcher) => {
                if self._disconnected.load(Ordering::Acquire) {
                    dispatcher.connected.store(false, Ordering::Release);
                }
                ExtensionStateConnectionPhase::Closing(Some(Arc::clone(&dispatcher.connected)))
            }
            ExtensionStateConnectionPhase::Closing(connected) => {
                ExtensionStateConnectionPhase::Closing(connected)
            }
            ExtensionStateConnectionPhase::Uninitialized => {
                ExtensionStateConnectionPhase::Closing(None)
            }
        };
        *phase = next;
    }
}

#[cfg(test)]
#[path = "../tests/ExtensionStateConnection.rs"]
mod tests;
