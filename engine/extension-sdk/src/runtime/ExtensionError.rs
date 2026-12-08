use std::fmt;

use nanika_protocol::{FrameError, ProtocolError};

/// Errors returned by extension handler callbacks or protocol transport operations.
#[derive(Debug)]
pub enum ExtensionError {
    Protocol(ProtocolError),
    Frame(FrameError),
    Fatal(Box<dyn std::error::Error + Send + Sync>)
}

impl ExtensionError {
    /// Builds a localized [`ProtocolError`] mapped from a Fluent message reference.
    pub fn protocol(code: impl Into<String>, reference: &str, detail: Option<&str>) -> Self {
        let mut error = ProtocolError::new(code.into(), nanika_protocol::message(reference, []));
        if let Some(detail) = detail {
            error = error.with_detail(detail);
        }
        Self::Protocol(error)
    }

    /// Wraps a fatal non-protocol error causing the extension runtime to exit with failure.
    pub fn fatal(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Fatal(error.into())
    }
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(error) => write!(formatter, "{}: {:?}", error.code, error.message),
            Self::Frame(error) => error.fmt(formatter),
            Self::Fatal(error) => error.fmt(formatter)
        }
    }
}

impl std::error::Error for ExtensionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Protocol(_) => None,
            Self::Frame(error) => Some(error),
            Self::Fatal(error) => Some(error.as_ref())
        }
    }
}

impl From<ProtocolError> for ExtensionError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

impl From<FrameError> for ExtensionError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
}

impl From<std::io::Error> for ExtensionError {
    fn from(error: std::io::Error) -> Self {
        Self::Frame(FrameError::from(error))
    }
}
