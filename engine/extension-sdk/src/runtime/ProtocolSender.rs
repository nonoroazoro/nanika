use std::io::{BufWriter, Write};
use std::sync::{Arc, Mutex};

use nanika_protocol::{FrameError, Message, ProtocolError, write_frame};

/// Thread-safe handle for writing framed protocol messages to the host stdout stream.
#[derive(Clone)]
pub struct ProtocolSender {
    _output: Arc<Mutex<BufWriter<Box<dyn Write + Send>>>>
}

impl ProtocolSender {
    pub(crate) fn new(output: Box<dyn Write + Send>) -> Self {
        Self {
            _output: Arc::new(Mutex::new(BufWriter::new(output)))
        }
    }

    /// Serializes and flushes a framed [`Message`] to the host.
    pub fn send(&self, message: &Message) -> Result<(), FrameError> {
        let mut output = self
            ._output
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        write_frame(&mut *output, message)
    }

    /// Sends a structured [`ProtocolError`] correlated to `request_id`.
    pub fn send_protocol_error(
        &self,
        request_id: Option<String>,
        error: ProtocolError
    ) -> Result<(), FrameError> {
        self.send(&Message::Error { request_id, error })
    }

    /// Sends a localized [`ProtocolError`] built from `code`, `reference`, and optional `detail`.
    pub fn send_error(
        &self,
        request_id: Option<String>,
        code: &str,
        reference: &str,
        detail: Option<&str>
    ) -> Result<(), FrameError> {
        let mut error = ProtocolError::new(code, nanika_protocol::message(reference, []));
        if let Some(detail) = detail {
            error = error.with_detail(detail);
        }
        self.send_protocol_error(request_id, error)
    }

    /// Flushes any buffered bytes on the underlying output writer.
    pub fn flush(&self) -> std::io::Result<()> {
        let mut output = self
            ._output
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        output.flush()
    }
}
