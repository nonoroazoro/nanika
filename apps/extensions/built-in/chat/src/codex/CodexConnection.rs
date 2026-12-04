use super::{CodexMessage, CodexRpcError};
use futures_lite::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use serde_json::{Value, json};
use std::{
    io,
    num::NonZeroUsize,
    time::{Duration, Instant}
};

/// One bounded, pull-based stdio connection. No reader task or unbounded event queue.
pub(crate) struct CodexConnection<R, W> {
    _reader: BufReader<R>,
    _writer: W,
    _frame: Vec<u8>,
    _received: u64,
    _limit: usize,
    _failed: bool
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> CodexConnection<R, W> {
    pub(crate) fn new(reader: R, writer: W, limit: NonZeroUsize) -> Self {
        Self {
            _reader: BufReader::new(reader),
            _writer: writer,
            _frame: Vec::new(),
            _received: 0,
            _limit: limit.get(),
            _failed: false
        }
    }

    /// Safe to interrupt while waiting: consumed bytes belong to this connection,
    /// rather than to the dropped read future. Stop and permission input can race this read.
    pub(crate) async fn next(&mut self) -> io::Result<CodexMessage> {
        self._check_open()?;
        loop {
            let bytes = match self._reader.fill_buf().await {
                Ok(bytes) => bytes,
                Err(error) => {
                    self._failed = true;
                    return Err(error);
                }
            };
            if bytes.is_empty() {
                self._failed = true;
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    if self._frame.is_empty() {
                        "Codex closed its output."
                    } else {
                        "Codex closed during a wire frame."
                    }
                ));
            }
            let newline = bytes.iter().position(|byte| *byte == b'\n');
            let length = newline.unwrap_or(bytes.len());
            if length > self._limit.saturating_sub(self._frame.len()) {
                self._failed = true;
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Codex frame exceeds byte limit."
                ));
            }
            self._frame.extend_from_slice(&bytes[..length]);
            let consumed = length + usize::from(newline.is_some());
            self._reader.consume(consumed);
            self._received = self._received.saturating_add(consumed as u64);
            if newline.is_some() {
                let result = CodexMessage::parse(&self._frame);
                self._frame.clear();
                self._failed = result.is_err();
                return result;
            }
        }
    }

    pub(crate) fn received_bytes(&self) -> u64 {
        self._received
    }

    pub(crate) async fn request(&mut self, id: u32, method: &str, params: Value) -> io::Result<()> {
        self._write(json!({"id": id, "method": method, "params": params}))
            .await
    }

    pub(crate) async fn notify(&mut self, method: &str) -> io::Result<()> {
        self._write(json!({"method": method})).await
    }

    /// Only the session owner may resolve a server request after user admission.
    pub(crate) async fn respond(
        &mut self,
        id: Value,
        result: Result<Value, CodexRpcError>
    ) -> io::Result<()> {
        if !CodexMessage::valid_id(&id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid Codex server request ID."
            ));
        }
        let response = match result {
            Ok(result) => json!({"id": id, "result": result}),
            Err(error) => json!({"id": id, "error": error})
        };
        self._write(response).await
    }

    fn _check_open(&self) -> io::Result<()> {
        if self._failed {
            Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "Codex connection is no longer usable."
            ))
        } else {
            Ok(())
        }
    }

    async fn _write(&mut self, value: Value) -> io::Result<()> {
        self._write_until(value, Instant::now() + Duration::from_secs(30))
            .await
    }

    async fn _write_until(&mut self, value: Value, deadline: Instant) -> io::Result<()> {
        self._check_open()?;
        let mut bytes = serde_json::to_vec(&value)?;
        if bytes.len() > self._limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Codex outgoing frame exceeds byte limit."
            ));
        }
        bytes.push(b'\n');
        // A cancelled or failed partial write cannot be retried on the same stream:
        // doing so could splice another request into an already accepted frame.
        self._failed = true;
        // Bound a stalled stdin write, including Stop and permission responses
        // sent outside control exchanges. This is not a model-turn deadline.
        futures_lite::future::race(
            async {
                self._writer.write_all(&bytes).await?;
                self._writer.flush().await
            },
            async {
                async_io::Timer::at(deadline).await;
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Codex input delivery was not confirmed. Reconnect before sending another request."
                ))
            }
        ).await?;
        self._failed = false;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/codex/CodexConnection.rs"]
mod tests;
