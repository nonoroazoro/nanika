use futures_lite::io::{AsyncRead, Cursor};
use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering}
    },
    task::{Context, Poll}
};

/// Pause a frame after the first fragment until the test admits its remaining bytes.
pub(super) struct FragmentedReader {
    _first: Cursor<Vec<u8>>,
    _rest: Cursor<Vec<u8>>,
    _ready: Arc<AtomicBool>
}

impl FragmentedReader {
    pub(super) fn new(first: &[u8], rest: &[u8], ready: Arc<AtomicBool>) -> Self {
        Self {
            _first: Cursor::new(first.to_vec()),
            _rest: Cursor::new(rest.to_vec()),
            _ready: ready
        }
    }
}

impl AsyncRead for FragmentedReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &mut [u8]
    ) -> Poll<io::Result<usize>> {
        if self._first.position() < self._first.get_ref().len() as u64 {
            return Pin::new(&mut self._first).poll_read(cx, bytes);
        }
        if self._ready.load(Ordering::Acquire) {
            Pin::new(&mut self._rest).poll_read(cx, bytes)
        } else {
            Poll::Pending
        }
    }
}
