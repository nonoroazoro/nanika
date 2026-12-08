use std::fmt::{Display, Formatter};

/// Structured failure emitted by [`crate::StateClient::receive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateError {
    UnsupportedSchemaVersion,
    InvalidRevision,
    ConcurrentConflict,
    HostOperationFailed,
    InvalidAcknowledgement,
    Decode(String),
    Reconcile(String)
}

impl Display for StateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion => {
                formatter.write_str("Unsupported state schema version.")
            }
            Self::InvalidRevision => formatter.write_str("Invalid state revision."),
            Self::ConcurrentConflict => {
                formatter.write_str("State changed concurrently. Retry saving this update.")
            }
            Self::HostOperationFailed => formatter.write_str("Host state operation failed."),
            Self::InvalidAcknowledgement => {
                formatter.write_str("Invalid state response acknowledgement.")
            }
            Self::Decode(detail) | Self::Reconcile(detail) => formatter.write_str(detail)
        }
    }
}

impl std::error::Error for StateError {}
