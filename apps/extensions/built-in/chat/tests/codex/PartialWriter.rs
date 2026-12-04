use futures_lite::io::AsyncWrite;
use std::{
    io,
    pin::Pin,
    task::{Context, Poll}
};

/// Accept one prefix, then leave the remaining write pending for cancellation.
#[derive(Default)]
pub(super) struct PartialWriter {
    pub(super) bytes: Vec<u8>
}

impl AsyncWrite for PartialWriter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8]
    ) -> Poll<io::Result<usize>> {
        if self.bytes.is_empty() {
            self.bytes.extend_from_slice(&bytes[..1]);
            Poll::Ready(Ok(1))
        } else {
            Poll::Pending
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
