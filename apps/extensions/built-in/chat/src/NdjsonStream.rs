use futures_lite::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use serde_json::Value;
use std::{
    io,
    num::NonZeroUsize,
    time::{Duration, Instant}
};

/// One bounded, pull-based NDJSON stream. No background reader task or unbounded queue.
pub struct NdjsonStream<R, W> {
    _reader: BufReader<R>,
    _writer: W,
    _frame: Vec<u8>,
    _received: u64,
    _limit: usize,
    _failed: bool,
    _label: &'static str
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> NdjsonStream<R, W> {
    pub fn new(reader: R, writer: W, limit: NonZeroUsize, label: &'static str) -> Self {
        Self {
            _reader: BufReader::new(reader),
            _writer: writer,
            _frame: Vec::new(),
            _received: 0,
            _limit: limit.get(),
            _failed: false,
            _label: label
        }
    }

    pub fn received_bytes(&self) -> u64 {
        self._received
    }

    #[cfg(test)]
    pub fn writer(&self) -> &W {
        &self._writer
    }

    /// Reads the next newline-delimited frame and decodes it via `parse`.
    /// Consumed bytes remain buffered on this stream so callers can safely race reads.
    pub async fn next_with<T>(
        &mut self,
        parse: impl FnOnce(&[u8]) -> io::Result<T>
    ) -> io::Result<T> {
        self.check_open()?;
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
                        format!("{} closed its output.", self._label)
                    } else {
                        format!("{} closed during a wire frame.", self._label)
                    }
                ));
            }
            let newline = bytes.iter().position(|byte| *byte == b'\n');
            let length = newline.unwrap_or(bytes.len());
            if length > self._limit.saturating_sub(self._frame.len()) {
                self._failed = true;
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} frame exceeds byte limit.", self._label)
                ));
            }
            self._frame.extend_from_slice(&bytes[..length]);
            let consumed = length + usize::from(newline.is_some());
            self._reader.consume(consumed);
            self._received = self._received.saturating_add(consumed as u64);
            if newline.is_some() {
                if self._frame.iter().all(u8::is_ascii_whitespace) {
                    self._clear_frame();
                    continue;
                }
                let result = parse(&self._frame);
                self._clear_frame();
                self._failed = result.is_err();
                return result;
            }
        }
    }

    fn _clear_frame(&mut self) {
        self._frame.clear();
        if self._frame.capacity() > 64 * 1024 {
            self._frame = Vec::new();
        }
    }

    pub async fn next_value(&mut self) -> io::Result<Value> {
        self.next_with(|frame| {
            serde_json::from_slice::<Value>(frame)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        })
        .await
    }

    pub fn check_open(&self) -> io::Result<()> {
        if self._failed {
            Err(io::Error::new(
                io::ErrorKind::NotConnected,
                format!("{} connection is no longer usable.", self._label)
            ))
        } else {
            Ok(())
        }
    }

    pub async fn write_value(&mut self, value: &Value) -> io::Result<()> {
        self.write_value_until(value, Instant::now() + Duration::from_secs(30))
            .await
    }

    pub async fn write_value_until(&mut self, value: &Value, deadline: Instant) -> io::Result<()> {
        self.check_open()?;
        let mut bytes = serde_json::to_vec(value)?;
        if bytes.len() > self._limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} outgoing frame exceeds byte limit.", self._label)
            ));
        }
        bytes.push(b'\n');
        // A cancelled or failed partial write cannot be retried on the same stream:
        // doing so could splice another request into an already accepted frame.
        self._failed = true;
        // Bound a stalled stdin write so Stop and permission responses cannot hang indefinitely.
        futures_lite::future::race(
            async {
                self._writer.write_all(&bytes).await?;
                self._writer.flush().await
            },
            async {
                async_io::Timer::at(deadline).await;
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "{} input delivery was not confirmed. Reconnect before sending another request.",
                        self._label
                    )
                ))
            }
        )
        .await?;
        self._failed = false;
        Ok(())
    }
}
