use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_lite::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use futures_lite::stream::Stream;
use serde_json::Value;
use std::{
    io,
    pin::Pin,
    task::{Context, Poll}
};

/// Cross-platform in-memory byte stream reader for transport tests.
pub(crate) struct DuplexReader {
    _rx: UnboundedReceiver<Vec<u8>>,
    _buf: Vec<u8>,
    _pos: usize
}

impl AsyncRead for DuplexReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        out: &mut [u8]
    ) -> Poll<io::Result<usize>> {
        if out.is_empty() {
            return Poll::Ready(Ok(0));
        }
        loop {
            if self._pos < self._buf.len() {
                let avail = self._buf.len() - self._pos;
                let count = avail.min(out.len());
                out[..count].copy_from_slice(&self._buf[self._pos..self._pos + count]);
                self._pos += count;
                if self._pos >= self._buf.len() {
                    self._buf.clear();
                    self._pos = 0;
                }
                return Poll::Ready(Ok(count));
            }
            match Pin::new(&mut self._rx).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => return Poll::Ready(Ok(0)),
                Poll::Ready(Some(chunk)) => {
                    if !chunk.is_empty() {
                        self._buf = chunk;
                        self._pos = 0;
                    }
                }
            }
        }
    }
}

/// Cross-platform in-memory byte stream writer paired with [`DuplexReader`].
pub(crate) struct DuplexWriter {
    _tx: UnboundedSender<Vec<u8>>
}

impl AsyncWrite for DuplexWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8]
    ) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        match self._tx.unbounded_send(buf.to_vec()) {
            Ok(()) => Poll::Ready(Ok(buf.len())),
            Err(_) => Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "duplex reader closed"
            )))
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self._tx.close_channel();
        Poll::Ready(Ok(()))
    }
}

pub(crate) fn duplex_pair() -> ((DuplexReader, DuplexWriter), (DuplexReader, DuplexWriter)) {
    let (a_tx, b_rx) = unbounded();
    let (b_tx, a_rx) = unbounded();
    (
        (
            DuplexReader {
                _rx: a_rx,
                _buf: Vec::new(),
                _pos: 0
            },
            DuplexWriter { _tx: a_tx }
        ),
        (
            DuplexReader {
                _rx: b_rx,
                _buf: Vec::new(),
                _pos: 0
            },
            DuplexWriter { _tx: b_tx }
        )
    )
}

pub(crate) async fn read_frame(reader: &mut BufReader<DuplexReader>) -> Value {
    let mut line = String::new();
    let bytes = reader.read_line(&mut line).await.unwrap();
    assert!(bytes > 0, "unexpected EOF reading JSON frame");
    serde_json::from_str(&line).unwrap()
}

pub(crate) async fn write_frame(writer: &mut DuplexWriter, value: &Value) {
    let mut bytes = serde_json::to_vec(value).unwrap();
    bytes.push(b'\n');
    writer.write_all(&bytes).await.unwrap();
    writer.flush().await.unwrap();
}
