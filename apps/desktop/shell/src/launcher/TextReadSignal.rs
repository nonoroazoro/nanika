use std::sync::{Condvar, Mutex};
use std::time::Instant;

/// Event-driven wakeup signal for active source text reads.
///
/// Replaces fixed-interval polling: wakes waiters immediately on worker reply,
/// channel disconnect, text invalidation, route transition, or shutdown.
#[derive(Default)]
pub(crate) struct TextReadSignal {
    _version: Mutex<u64>,
    _changed: Condvar
}

impl TextReadSignal {
    pub(crate) fn version(&self) -> u64 {
        *self
            ._version
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn notify(&self) {
        let mut version = self
            ._version
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *version = version.saturating_add(1);
        self._changed.notify_all();
    }

    pub(crate) fn wait_until(&self, seen: u64, deadline: Instant) -> u64 {
        let mut version = self
            ._version
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        while *version == seen {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (guard, timeout) = self
                ._changed
                .wait_timeout(version, deadline - now)
                .unwrap_or_else(|error| error.into_inner());
            version = guard;
            if timeout.timed_out() {
                break;
            }
        }
        *version
    }
}
