use std::io::{self, BufWriter, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::thread::JoinHandle;

use nanika_protocol::{FrameError, Message, write_frame};

/// Bounded capacity covering host requests plus concurrent state worker and rejection replies.
const EXTENSION_INPUT_CAPACITY: usize = 32;

/// Each producer owns its write acknowledgement; replies cannot cross callers.
pub(crate) struct ExtensionWrite {
    pub(crate) message: Message,
    pub(crate) completion: SyncSender<Result<(), FrameError>>
}

/// One bounded writer per transport. The transport owner remains able to terminate a blocked pipe.
pub(crate) struct ExtensionInput {
    _requests: Option<SyncSender<ExtensionWrite>>,
    _finished: Arc<AtomicBool>,
    _thread: JoinHandle<()>
}

impl ExtensionInput {
    pub(crate) fn spawn(input: impl Write + Send + 'static) -> io::Result<Self> {
        let (requests, pending) = mpsc::sync_channel::<ExtensionWrite>(EXTENSION_INPUT_CAPACITY);
        let finished = Arc::new(AtomicBool::new(false));
        let worker_finished = Arc::clone(&finished);
        let thread = std::thread::Builder::new()
            .name("nanika-extension-input".to_owned())
            .spawn(move || {
                let mut input = BufWriter::new(input);
                while let Ok(write) = pending.recv() {
                    let result = write_frame(&mut input, &write.message);
                    let failed = result.is_err();
                    // A caller can stop observing an accepted write. Preserve
                    // subsequent producers and never retry a partial frame.
                    let _ = write.completion.send(result);
                    if failed {
                        break;
                    }
                }
                // Discard any partial frame after a failed write. Drop must never retry a flush.
                let _ = input.into_parts();
                worker_finished.store(true, Ordering::Release);
            })?;
        Ok(Self {
            _requests: Some(requests),
            _finished: finished,
            _thread: thread
        })
    }

    pub(crate) fn sender(&self) -> Option<&SyncSender<ExtensionWrite>> {
        self._requests.as_ref()
    }

    pub(crate) fn close_sender(&mut self) {
        self._requests = None;
    }

    pub(crate) fn is_finished(&self) -> bool {
        self._finished.load(Ordering::Acquire)
    }

    /// After the last acknowledged write, closing the queue delivers EOF. On abort the owner
    /// must terminate the process tree first, which releases any blocked write before joining.
    pub(crate) fn close(mut self) -> io::Result<()> {
        self._requests = None;
        self._thread
            .join()
            .map_err(|_| io::Error::other("extension input writer panicked"))
    }
}
