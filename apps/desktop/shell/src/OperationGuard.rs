use std::sync::Arc;

use nanika_host::OperationError;

use crate::{OperationKind, ShellLifecycle};

/// Owned RAII registration for one in-flight shell operation.
pub(crate) struct OperationGuard {
    _lifecycle: Arc<ShellLifecycle>,
    _counts_as_active_work: bool
}

impl OperationGuard {
    pub(crate) fn acquire(
        lifecycle: &Arc<ShellLifecycle>,
        kind: OperationKind
    ) -> Result<Self, OperationError> {
        let counts_as_active_work = lifecycle.admit_operation(kind)?;
        Ok(Self {
            _lifecycle: Arc::clone(lifecycle),
            _counts_as_active_work: counts_as_active_work
        })
    }
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        if self._counts_as_active_work {
            self._lifecycle.finish_operation();
        }
    }
}
