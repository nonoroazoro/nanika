use nanika_platform::{ProcessTree, configure_process_command};
use std::io;

/// Worker-owned CLI process tree. Keep this owner alive while accepted work runs.
/// Callers own lifecycle policy; hiding or closing a view must not drop this owner.
/// Cleanup is blocking and must stay off host/UI event loops.
pub struct AgentProcess {
    _child: async_process::Child,
    _tree: ProcessTree,
    _closed: bool
}

impl AgentProcess {
    pub fn spawn(mut command: std::process::Command) -> io::Result<Self> {
        configure_process_command(&mut command);
        let mut child = async_process::Command::from(command)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        match ProcessTree::attach_async(&child) {
            Ok(tree) => Ok(Self {
                _child: child,
                _tree: tree,
                _closed: false
            }),
            Err(error) => {
                let _ = child.kill();
                let _ = futures_lite::future::block_on(child.status());
                Err(error)
            }
        }
    }

    /// Transfer the single stdio pair into the native connection without transferring process ownership.
    pub fn take_stdio(
        &mut self
    ) -> io::Result<(async_process::ChildStdin, async_process::ChildStdout)> {
        if self._child.stdin.is_none() || self._child.stdout.is_none() {
            return Err(io::Error::other("agent stdio was already taken"));
        }
        Ok((
            self._child.stdin.take().unwrap(),
            self._child.stdout.take().unwrap()
        ))
    }

    /// Terminate and reap the entire owned tree. Only the lifecycle owner may choose this policy.
    pub fn close(&mut self) -> io::Result<()> {
        if self._closed {
            return Ok(());
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            // Match ProcessProbe: Darwin may deny a signal while the last member
            // transitions to a zombie. Retry without treating denial as completion.
            match self._tree.terminate(self._child.id()) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    if std::time::Instant::now() >= deadline {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error)
            }
            if self._child.try_status()?.is_some() && self._tree.is_empty(self._child.id())? {
                break;
            }
            if std::time::Instant::now() >= deadline {
                return Err(io::Error::other("agent process tree cleanup timed out"));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self._closed = true;
        Ok(())
    }
}

impl Drop for AgentProcess {
    fn drop(&mut self) {
        if let Err(error) = self.close() {
            eprintln!("agent cleanup failed: {error}");
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/AgentProcess.rs"]
mod tests;
