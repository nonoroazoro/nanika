#[derive(Debug, thiserror::Error)]
pub enum ExtensionStateError {
    #[error("invalid extension state namespace or byte limit")]
    InvalidScope,
    #[error("extension state must be a bounded JSON object")]
    InvalidDocument,
    #[error("extension state revision conflict; current revision is {current_revision}")]
    Conflict { current_revision: u64 },
    #[error("extension state revision exhausted")]
    RevisionExhausted,
    #[error("extension state storage failed: {0}")]
    Storage(#[from] rusqlite::Error)
}
