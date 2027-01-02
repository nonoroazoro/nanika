use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use super::CoalescedMode;

struct _ExitBusyReset(Arc<AtomicBool>);

impl Drop for _ExitBusyReset {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Serializes background refresh work without polling and joins cleanly on shutdown.
pub(crate) struct CoalescedWorker {
    _name: &'static str,
    _mode: CoalescedMode,
    _wakes: SyncSender<()>,
    _stopping: Arc<AtomicBool>,
    _busy: Arc<AtomicBool>,
    _thread: Mutex<Option<JoinHandle<()>>>
}

impl CoalescedWorker {
    pub(crate) fn spawn(
        name: &'static str,
        mode: CoalescedMode,
        mut work: impl FnMut() + Send + 'static
    ) -> std::io::Result<Self> {
        let (wakes, receiver) = mpsc::sync_channel(1);
        let stopping = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let worker_stopping = Arc::clone(&stopping);
        let worker_busy = Arc::clone(&busy);
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // Declared before `receiver` so unwinding closes the channel before clearing `_busy`.
                let _exit_reset = (mode == CoalescedMode::JoinActive)
                    .then(|| _ExitBusyReset(Arc::clone(&worker_busy)));
                let receiver = receiver;
                while receiver.recv().is_ok() {
                    if worker_stopping.load(Ordering::Acquire) {
                        break;
                    }
                    work();
                    if mode == CoalescedMode::JoinActive {
                        worker_busy.store(false, Ordering::Release);
                    }
                }
            })?;
        Ok(Self {
            _name: name,
            _mode: mode,
            _wakes: wakes,
            _stopping: stopping,
            _busy: busy,
            _thread: Mutex::new(Some(thread))
        })
    }

    pub(crate) fn wake_sender(&self) -> Option<SyncSender<()>> {
        (self._mode == CoalescedMode::FollowUp).then(|| self._wakes.clone())
    }

    pub(crate) fn wake(&self) {
        if self._stopping.load(Ordering::Acquire) {
            return;
        }
        if self._mode == CoalescedMode::JoinActive && self._busy.swap(true, Ordering::AcqRel) {
            return;
        }
        match self._wakes.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => {}
            Err(TrySendError::Disconnected(())) => {
                if self._mode == CoalescedMode::JoinActive {
                    self._busy.store(false, Ordering::Release);
                }
                tracing::error!(worker = self._name, "coalesced worker is closed");
            }
        }
    }

    pub(crate) fn shutdown(&self) {
        self._stopping.store(true, Ordering::Release);
        let _ = self._wakes.try_send(());
        let thread = self
            ._thread
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(thread) = thread
            && thread.join().is_err()
        {
            tracing::error!(worker = self._name, "coalesced worker panicked");
        }
    }
}

impl Drop for CoalescedWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
#[path = "../../tests/worker/CoalescedWorker.rs"]
mod tests;
