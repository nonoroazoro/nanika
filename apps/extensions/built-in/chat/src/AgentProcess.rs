use nanika_platform::{ProcessTree, configure_process_command};
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex}
};

const MAX_STDERR_TAIL_BYTES: usize = 8 * 1024;
const STDERR_DRAIN_GRACE: std::time::Duration = std::time::Duration::from_millis(50);

/// Worker-owned CLI process tree. Keep this owner alive while accepted work runs.
/// Callers own lifecycle policy; hiding or closing a view must not drop this owner.
/// Cleanup is blocking and must stay off host/UI event loops.
pub struct AgentProcess {
    _child: async_process::Child,
    _tree: ProcessTree,
    _stderr_tail: Arc<Mutex<VecDeque<u8>>>,
    _stderr_stop: Option<futures_channel::oneshot::Sender<()>>,
    _stderr_thread: Option<std::thread::JoinHandle<()>>,
    _closed: bool
}

impl AgentProcess {
    /// Applies an explicit agent proxy URL and loopback `NO_PROXY` entries when configured.
    pub fn apply_proxy(command: &mut std::process::Command, proxy: Option<&str>) {
        let Some(proxy) = proxy.filter(|value| !value.is_empty()) else {
            return;
        };
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy"
        ] {
            command.env(key, proxy);
        }
        let no_proxy = _merged_no_proxy(command);
        command.env("NO_PROXY", &no_proxy);
        command.env("no_proxy", &no_proxy);
    }

    pub fn spawn(mut command: std::process::Command) -> io::Result<Self> {
        configure_process_command(&mut command);
        let mut child = async_process::Command::from(command)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(512)));
        let (stop_tx, stop_rx) = futures_channel::oneshot::channel();
        let stderr_thread = if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            match std::thread::Builder::new()
                .name("chat-agent-stderr".to_owned())
                .spawn(move || _drain_stderr(stderr, tail, stop_rx))
            {
                Ok(handle) => Some(handle),
                Err(error) => {
                    let _ = child.kill();
                    let _ = futures_lite::future::block_on(child.status());
                    return Err(error);
                }
            }
        } else {
            None
        };
        let stderr_stop = stderr_thread.as_ref().map(|_| stop_tx);
        match ProcessTree::attach_async(&child) {
            Ok(tree) => Ok(Self {
                _child: child,
                _tree: tree,
                _stderr_tail: stderr_tail,
                _stderr_stop: stderr_stop,
                _stderr_thread: stderr_thread,
                _closed: false
            }),
            Err(error) => {
                let _ = child.kill();
                let _ = futures_lite::future::block_on(child.status());
                if let Some(tx) = stderr_stop {
                    let _ = tx.send(());
                }
                if let Some(handle) = stderr_thread {
                    let _ = handle.join();
                }
                Err(error)
            }
        }
    }

    /// Returns a bounded, control-sanitized tail of the child's stderr output.
    pub fn stderr_tail(&self) -> String {
        let bytes: Vec<u8> = match self._stderr_tail.lock() {
            Ok(guard) => guard.iter().copied().collect(),
            Err(poisoned) => poisoned.into_inner().iter().copied().collect()
        };
        let text = String::from_utf8_lossy(&bytes);
        let cleaned: String = text
            .chars()
            .map(|ch| {
                if ch.is_control() && !matches!(ch, '\n' | '\t') {
                    ' '
                } else {
                    ch
                }
            })
            .collect();
        cleaned.trim().to_owned()
    }

    /// Enriches a stream error with captured stderr diagnostics when the process closed unexpectedly.
    pub fn attach_stderr_on_error<T>(&self, result: io::Result<T>) -> io::Result<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                let tail = self.stderr_tail();
                if tail.is_empty() {
                    Err(error)
                } else {
                    Err(io::Error::new(error.kind(), format!("{error}: {tail}")))
                }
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
        let outcome = loop {
            // Match ProcessProbe: Darwin may deny a signal while the last member
            // transitions to a zombie. Retry without treating denial as completion.
            match self._tree.terminate(self._child.id()) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    if std::time::Instant::now() >= deadline {
                        break Err(error);
                    }
                }
                Err(error) => break Err(error)
            }
            match (
                self._child.try_status(),
                self._tree.is_empty(self._child.id())
            ) {
                (Ok(Some(_)), Ok(true)) => break Ok(()),
                (Err(error), _) | (_, Err(error)) => break Err(error),
                _ => {}
            }
            if std::time::Instant::now() >= deadline {
                break Err(io::Error::other("agent process tree cleanup timed out"));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        if outcome.is_ok() || std::time::Instant::now() >= deadline {
            self._closed = true;
        }
        self._finish_stderr();
        outcome
    }

    fn _finish_stderr(&mut self) {
        if let Some(stop) = self._stderr_stop.take() {
            let _ = stop.send(());
        }
        if let Some(handle) = self._stderr_thread.take() {
            let _ = handle.join();
        }
    }
}

fn _append_stderr(tail: &Mutex<VecDeque<u8>>, slice: &[u8]) {
    let mut guard = match tail.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner()
    };
    if slice.len() >= MAX_STDERR_TAIL_BYTES {
        guard.clear();
        guard.extend(&slice[slice.len() - MAX_STDERR_TAIL_BYTES..]);
    } else {
        let overflow = (guard.len() + slice.len()).saturating_sub(MAX_STDERR_TAIL_BYTES);
        for _ in 0..overflow {
            guard.pop_front();
        }
        guard.extend(slice);
    }
}

fn _drain_stderr(
    mut stderr: async_process::ChildStderr,
    tail: Arc<Mutex<VecDeque<u8>>>,
    mut stop: futures_channel::oneshot::Receiver<()>
) {
    use futures_lite::io::AsyncReadExt;

    futures_lite::future::block_on(async move {
        let mut chunk = [0u8; 2048];
        loop {
            match futures_lite::future::race(async { Some(stderr.read(&mut chunk).await) }, async {
                let _ = (&mut stop).await;
                None
            })
            .await
            {
                Some(Ok(0)) | Some(Err(_)) => return,
                Some(Ok(count)) => _append_stderr(&tail, &chunk[..count]),
                None => break
            }
        }
        // Give buffered child stderr up to 50ms to flush without blocking if a detached grandchild held FD 2.
        let deadline = std::time::Instant::now() + STDERR_DRAIN_GRACE;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match futures_lite::future::race(async { Some(stderr.read(&mut chunk).await) }, async {
                async_io::Timer::after(remaining).await;
                None
            })
            .await
            {
                Some(Ok(0)) | Some(Err(_)) | None => break,
                Some(Ok(count)) => _append_stderr(&tail, &chunk[..count])
            }
        }
    });
}

impl Drop for AgentProcess {
    fn drop(&mut self) {
        if let Err(error) = self.close() {
            eprintln!("agent cleanup failed: {error}");
        }
    }
}

fn _merge_no_proxy_lists(sources: &[&str]) -> String {
    let mut entries: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
    for raw in sources {
        for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !entries.iter().any(|current| current == part) {
                entries.push(part.to_owned());
            }
        }
    }
    entries.join(",")
}

fn _merged_no_proxy(command: &std::process::Command) -> String {
    let mut owned_sources = Vec::new();
    for (key, value) in command.get_envs() {
        if (key == "NO_PROXY" || key == "no_proxy")
            && let Some(raw) = value.and_then(|val| val.to_str())
        {
            owned_sources.push(raw.to_owned());
        }
    }
    for key in ["NO_PROXY", "no_proxy"] {
        if let Ok(existing) = std::env::var(key) {
            owned_sources.push(existing);
        }
    }
    let refs: Vec<&str> = owned_sources.iter().map(String::as_str).collect();
    _merge_no_proxy_lists(&refs)
}

#[cfg(all(test, target_os = "macos"))]
#[path = "../tests/AgentProcess.rs"]
mod tests;
