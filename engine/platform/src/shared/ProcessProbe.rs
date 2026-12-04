use std::io;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::{ProcessTree, configure_process_command};
use futures_lite::{future, io::AsyncReadExt};

/// Owns a short discovery/version probe. Call on a worker, never a UI thread.
pub struct ProcessProbe {
    _child: async_process::Child,
    _tree: ProcessTree,
    _closed: bool
}

impl ProcessProbe {
    /// Capture bounded diagnostics without logging them. Always close the owned tree,
    /// including when its leader exits while descendants still hold output pipes.
    pub fn run(
        mut command: Command,
        timeout: Duration,
        should_cancel: impl Fn() -> bool
    ) -> io::Result<Output> {
        if timeout.is_zero() || timeout > Duration::from_secs(30) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "probe timeout must be between zero and 30 seconds"
            ));
        }
        if should_cancel() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "probe cancelled"
            ));
        }
        configure_process_command(&mut command);
        let mut child = async_process::Command::from(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let tree = match ProcessTree::attach_async(&child) {
            Ok(tree) => tree,
            Err(error) => {
                let _ = child.kill();
                let _ = future::block_on(child.status());
                return Err(error);
            }
        };
        let mut owner = Self {
            _child: child,
            _tree: tree,
            _closed: false
        };
        let mut stdout = owner
            ._child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("probe stdout missing"))?;
        let mut stderr = owner
            ._child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("probe stderr missing"))?;
        let result = future::block_on(future::race(
            async {
                let ((stdout, stderr), status) = future::try_zip(
                    future::try_zip(Self::_read(&mut stdout), Self::_read(&mut stderr)),
                    owner._child.status()
                )
                .await?;
                Ok(Output {
                    status,
                    stdout,
                    stderr
                })
            },
            async {
                let deadline = Instant::now() + timeout;
                loop {
                    if should_cancel() {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "probe cancelled"
                        ));
                    }
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "probe timed out"));
                    }
                    async_io::Timer::after(Duration::from_millis(10)).await;
                }
            }
        ));
        // Cleanup failure takes precedence: never claim a completed probe while
        // its owned descendants may still be executing.
        owner._close().map_err(|error| {
            io::Error::new(error.kind(), format!("probe cleanup failed: {error}"))
        })?;
        result
    }

    async fn _read(input: impl futures_lite::io::AsyncRead + Unpin) -> io::Result<Vec<u8>> {
        const LIMIT: usize = 65_536;
        let mut bytes = Vec::new();
        input
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() > LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "probe output exceeds 64 KiB"
            ));
        }
        Ok(bytes)
    }

    fn _close(&mut self) -> io::Result<()> {
        if self._closed {
            return Ok(());
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            // Darwin can deny a signal while the last member is transitioning
            // to a zombie. Retry within the cleanup budget; denial is never exit.
            match self._tree.terminate(self._child.id()) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    if Instant::now() >= deadline {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error)
            }
            if self._child.try_status()?.is_some() && self._tree.is_empty(self._child.id())? {
                break;
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other("probe tree cleanup timed out"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self._closed = true;
        Ok(())
    }
}

impl Drop for ProcessProbe {
    fn drop(&mut self) {
        if let Err(error) = self._close() {
            tracing::error!(%error, "probe cleanup failed");
        }
    }
}
