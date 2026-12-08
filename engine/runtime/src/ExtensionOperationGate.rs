use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};

use crate::{OperationError, OperationErrorCode as Code};

pub(crate) struct ExtensionOperationReservation {
    _gate: Arc<ExtensionOperationGate>,
    _extension_id: String
}

impl ExtensionOperationReservation {
    pub(crate) fn new(gate: Arc<ExtensionOperationGate>, extension_id: String) -> Self {
        Self {
            _gate: gate,
            _extension_id: extension_id
        }
    }
}

impl Drop for ExtensionOperationReservation {
    fn drop(&mut self) {
        self._gate.release(&self._extension_id);
    }
}

/// One accepted settings or lifecycle operation per installed extension.
#[derive(Default)]
pub(crate) struct ExtensionOperationGate {
    _state: Mutex<(bool, HashSet<String>)>,
    _idle: Condvar,
    _released: crate::ExtensionNotifier
}

impl ExtensionOperationGate {
    pub(crate) fn reserve(
        self: &Arc<Self>,
        extension_id: &str
    ) -> Result<ExtensionOperationReservation, OperationError> {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if state.0 {
            return Err(OperationError::new(Code::ApplicationShuttingDown));
        }
        if !state.1.insert(extension_id.to_owned()) {
            return Err(OperationError::new(Code::OperationPending));
        }
        Ok(ExtensionOperationReservation::new(
            Arc::clone(self),
            extension_id.to_owned()
        ))
    }

    pub(crate) fn set_release_notifier(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        *self
            ._released
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(notify);
    }

    pub(crate) fn close(&self) {
        self._state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .0 = true;
    }

    pub(crate) fn wait_idle(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        while !state.1.is_empty() {
            state = self
                ._idle
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
    }

    pub(crate) fn release(&self, extension_id: &str) {
        self._state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .1
            .remove(extension_id);
        self._idle.notify_all();
        let notify = self
            ._released
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(notify) = notify {
            notify();
        }
    }
}

#[cfg(test)]
#[path = "../tests/ExtensionOperationGate.rs"]
mod tests;
