use std::io::PipeWriter;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

/// Platform-owned instance guard; dropping it ends the activation source.
#[derive(Debug)]
pub struct SingleInstance {
    pub(super) events: Option<Receiver<crate::PlatformEvent>>,
    pub(super) event_thread: Option<JoinHandle<()>>,
    pub(super) stop_pipe: Option<PipeWriter>,
    pub(super) lock_file: std::fs::File,
    pub(super) activation_path: std::path::PathBuf
}

impl SingleInstance {
    pub fn take_events(&mut self) -> Result<Receiver<crate::PlatformEvent>, crate::PlatformError> {
        self.events
            .take()
            .ok_or(crate::PlatformError::ActivationChannelClosed)
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;

        // Closing the write end immediately wakes `poll()` on the listener thread.
        self.stop_pipe.take();
        if let Some(thread) = self.event_thread.take()
            && thread.join().is_err()
        {
            tracing::error!("single-instance event thread panicked during shutdown");
        }
        let _ = std::fs::remove_file(&self.activation_path);
        unsafe {
            let _ = libc::flock(self.lock_file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}
