/// Result of reconciling an uncertain or conflicting state write against a remote read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateReconcile {
    AlreadyApplied,
    RetryWrite
}
