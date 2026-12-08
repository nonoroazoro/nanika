use crate::chat_event::ChatEvent;
use nanika_extension_chat::{ChatConfig, ProviderDiscovery};
use nanika_extension_sdk::EventSender;
use nanika_platform::ExecutableResolver;
use std::io;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicU64, Ordering}
};
use std::thread::JoinHandle;

#[derive(Default)]
struct DiscoveryQueue {
    next: Option<(u64, ChatConfig)>,
    closed: bool
}

/// One running scan and one replaceable pending snapshot. This owns discovery only, never turns.
pub(crate) struct DiscoveryWorker {
    _queue: Arc<(Mutex<DiscoveryQueue>, Condvar)>,
    _current: Arc<AtomicU64>,
    _next: u64,
    _thread: Option<JoinHandle<()>>
}

impl DiscoveryWorker {
    pub(crate) fn start(
        resolver: ExecutableResolver,
        output: EventSender<ChatEvent>
    ) -> io::Result<Self> {
        let queue = Arc::new((Mutex::new(DiscoveryQueue::default()), Condvar::new()));
        let current = Arc::new(AtomicU64::new(0));
        let worker_queue = queue.clone();
        let worker_current = current.clone();
        let thread = std::thread::Builder::new()
            .name("chat-discovery".into())
            .spawn(move || {
                let discovery = ProviderDiscovery::new(resolver);
                loop {
                    let request = {
                        let (lock, wake) = &*worker_queue;
                        let mut state = lock.lock().unwrap();
                        while !state.closed && state.next.is_none() {
                            state = wake.wait(state).unwrap();
                        }
                        if state.closed {
                            return;
                        }
                        state.next.take().unwrap()
                    };
                    let (ticket, configuration) = request;
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        discovery.scan(&configuration, || {
                            worker_current.load(Ordering::Acquire) != ticket
                        })
                    }))
                    .unwrap_or_else(|_| Err(io::Error::other("discovery worker panicked")));
                    if worker_current.load(Ordering::Acquire) == ticket
                        && output
                            .send(ChatEvent::Discovered { ticket, result })
                            .is_err()
                    {
                        return;
                    }
                }
            })?;
        Ok(Self {
            _queue: queue,
            _current: current,
            _next: 0,
            _thread: Some(thread)
        })
    }

    pub(crate) fn request(&mut self, configuration: ChatConfig) -> io::Result<u64> {
        self._next = self
            ._next
            .checked_add(1)
            .ok_or_else(|| io::Error::other("discovery revision exhausted"))?;
        self._current.store(self._next, Ordering::Release);
        let (lock, wake) = &*self._queue;
        lock.lock().unwrap().next = Some((self._next, configuration));
        wake.notify_one();
        Ok(self._next)
    }

    pub(crate) fn cancel(&mut self) {
        self._current.store(0, Ordering::Release);
        self._queue.0.lock().unwrap().next = None;
    }
}

impl Drop for DiscoveryWorker {
    fn drop(&mut self) {
        self.cancel();
        let (lock, wake) = &*self._queue;
        lock.lock().unwrap().closed = true;
        wake.notify_one();
        // The event receiver must be dropped first so a completed scan cannot block shutdown
        // while publishing to a full inbox. ProcessProbe settles its owned tree before returning.
        if let Some(thread) = self._thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/DiscoveryWorker.rs"]
mod tests;
