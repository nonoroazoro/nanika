use std::sync::{Condvar, Mutex};

use nanika_host::{OperationError, OperationErrorCode as Code};

use crate::OperationKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum _Phase {
    #[default]
    Running,
    QuitConfirming,
    QuitApproved,
    ShuttingDown,
    ShutdownComplete
}

#[derive(Default)]
struct _LifecycleState {
    phase: _Phase,
    active_work: usize,
    quit_attempt: u64,
    last_quit_approved: bool,
    exit_active: bool
}

struct _QuitConfirmReset<'a> {
    lifecycle: &'a ShellLifecycle,
    settled: bool
}

impl Drop for _QuitConfirmReset<'_> {
    fn drop(&mut self) {
        if !self.settled {
            self.lifecycle._cancel_quit_confirmation();
        }
    }
}

/// Non-blocking shell admission table and quit coordinator.
///
/// Critical sections cover only in-memory state transitions; slow extension IPC
/// never holds a global write lock or blocks quit confirmation.
#[derive(Default)]
pub(crate) struct ShellLifecycle {
    _state: Mutex<_LifecycleState>,
    _changed: Condvar
}

impl ShellLifecycle {
    pub(crate) fn admit_operation(&self, kind: OperationKind) -> Result<bool, OperationError> {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match state.phase {
            _Phase::Running => {}
            _Phase::QuitConfirming => {
                return Err(OperationError::with_detail(
                    Code::OperationPending,
                    "A lifecycle operation is in progress. Try again after it finishes."
                ));
            }
            _Phase::QuitApproved | _Phase::ShuttingDown | _Phase::ShutdownComplete => {
                return Err(OperationError::new(Code::ApplicationShuttingDown));
            }
        }
        let counts_as_active_work = kind.counts_as_active_work();
        if counts_as_active_work {
            state.active_work += 1;
        }
        Ok(counts_as_active_work)
    }

    pub(crate) fn finish_operation(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.active_work = state.active_work.saturating_sub(1);
    }

    pub(crate) fn is_stopping(&self) -> bool {
        let state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        !matches!(state.phase, _Phase::Running)
    }

    pub(crate) fn is_shutting_down(&self) -> bool {
        let state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        matches!(
            state.phase,
            _Phase::QuitApproved | _Phase::ShuttingDown | _Phase::ShutdownComplete
        )
    }

    pub(crate) fn is_shutdown_complete(&self) -> bool {
        let state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.phase == _Phase::ShutdownComplete
    }

    pub(crate) fn try_begin_exit(&self) -> bool {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if state.exit_active || !matches!(state.phase, _Phase::Running) {
            return false;
        }
        state.exit_active = true;
        true
    }

    pub(crate) fn finish_exit(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.exit_active = false;
        self._changed.notify_all();
    }

    pub(crate) fn run_shutdown(&self, body: impl FnOnce()) -> bool {
        struct _ShutdownComplete<'a>(&'a ShellLifecycle);

        impl Drop for _ShutdownComplete<'_> {
            fn drop(&mut self) {
                self.0.mark_shutdown_complete();
            }
        }

        if !self.begin_shutdown() {
            return false;
        }
        let _complete = _ShutdownComplete(self);
        body();
        true
    }

    pub(crate) fn mark_shutdown_complete(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.phase = _Phase::ShutdownComplete;
        state.exit_active = false;
        self._changed.notify_all();
    }

    pub(crate) fn wait_shutdown_complete(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        while state.phase != _Phase::ShutdownComplete {
            state = self
                ._changed
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
    }

    #[cfg(test)]
    pub(crate) fn has_in_flight_work(&self) -> bool {
        let state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.active_work > 0
    }

    /// Transitions through quit inspection without blocking behind hung extensions.
    pub(crate) fn prepare_quit(
        &self,
        has_background_work: impl FnOnce() -> bool,
        confirm: impl FnOnce() -> bool
    ) -> bool {
        let in_flight_work = {
            let mut state = self
                ._state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if state.phase == _Phase::QuitConfirming {
                let attempt = state.quit_attempt;
                while state.phase == _Phase::QuitConfirming && state.quit_attempt == attempt {
                    state = self
                        ._changed
                        .wait(state)
                        .unwrap_or_else(|error| error.into_inner());
                }
                return state.last_quit_approved
                    || matches!(
                        state.phase,
                        _Phase::QuitApproved | _Phase::ShuttingDown | _Phase::ShutdownComplete
                    );
            }
            match state.phase {
                _Phase::QuitApproved | _Phase::ShuttingDown | _Phase::ShutdownComplete => {
                    return true;
                }
                _Phase::QuitConfirming => unreachable!(),
                _Phase::Running => {
                    let active = state.active_work > 0;
                    state.phase = _Phase::QuitConfirming;
                    state.quit_attempt += 1;
                    state.last_quit_approved = false;
                    active
                }
            }
        };
        let mut guard = _QuitConfirmReset {
            lifecycle: self,
            settled: false
        };
        let has_work = in_flight_work || has_background_work();
        let approved = !has_work || confirm();
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        guard.settled = true;
        match state.phase {
            _Phase::QuitApproved | _Phase::ShuttingDown | _Phase::ShutdownComplete => true,
            _Phase::QuitConfirming => {
                state.last_quit_approved = approved;
                state.phase = if approved {
                    _Phase::QuitApproved
                } else {
                    _Phase::Running
                };
                self._changed.notify_all();
                approved
            }
            _Phase::Running => false
        }
    }

    pub(crate) fn begin_shutdown(&self) -> bool {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if matches!(state.phase, _Phase::ShuttingDown | _Phase::ShutdownComplete) {
            return false;
        }
        state.phase = _Phase::ShuttingDown;
        self._changed.notify_all();
        true
    }

    fn _cancel_quit_confirmation(&self) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if state.phase == _Phase::QuitConfirming {
            state.phase = _Phase::Running;
            state.last_quit_approved = false;
            self._changed.notify_all();
        }
    }
}

#[cfg(test)]
#[path = "../tests/ShellLifecycle.rs"]
mod tests;
