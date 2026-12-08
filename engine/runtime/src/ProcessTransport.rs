use std::collections::VecDeque;
use std::io::{self, BufReader, Read};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use nanika_extension_package::ExtensionProtocol;
use nanika_platform::{ProcessTree, configure_process_command};
use nanika_protocol::{FrameError, Message, read_frame};

use crate::{
    ExtensionCommand, ExtensionInput, ExtensionLimits, FrameReader, SupervisorError,
    TransportControl, TransportParts
};

/// Spawns and manages an OS child process transport with process-tree containment.
pub(crate) struct ProcessTransport;

impl ProcessTransport {
    pub(crate) fn spawn(
        command: ExtensionCommand,
        limits: ExtensionLimits
    ) -> io::Result<TransportParts> {
        let mut process = Command::new(&command.program);
        process
            .args(&command.arguments)
            .envs(command.environment.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_process_command(&mut process);
        let mut child = process.spawn()?;
        let process_tree = match ProcessTree::attach_std(&child) {
            Ok(process_tree) => process_tree,
            Err(error) => {
                _cleanup_failed_spawn(&mut child, None);
                return Err(error);
            }
        };
        let Some(stdin) = child.stdin.take() else {
            _cleanup_failed_spawn(&mut child, Some(&process_tree));
            return Err(io::Error::other("extension stdin was not piped"));
        };
        let Some(stdout) = child.stdout.take() else {
            _cleanup_failed_spawn(&mut child, Some(&process_tree));
            return Err(io::Error::other("extension stdout was not piped"));
        };
        let Some(stderr) = child.stderr.take() else {
            _cleanup_failed_spawn(&mut child, Some(&process_tree));
            return Err(io::Error::other("extension stderr was not piped"));
        };

        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let stderr_output = Arc::clone(&stderr_tail);
        let stderr_limit = limits.stderr_tail_bytes;
        let stderr_source = command.program.display().to_string();
        let stderr_thread = match std::thread::Builder::new()
            .name("nanika-extension-stderr".to_owned())
            .spawn(move || _drain_stderr(stderr, &stderr_output, stderr_limit, &stderr_source))
        {
            Ok(thread) => thread,
            Err(error) => {
                _cleanup_failed_spawn(&mut child, Some(&process_tree));
                return Err(error);
            }
        };

        let input = match ExtensionInput::spawn(stdin) {
            Ok(input) => input,
            Err(error) => {
                _cleanup_failed_spawn(&mut child, Some(&process_tree));
                let _ = stderr_thread.join();
                return Err(error);
            }
        };

        Ok(TransportParts {
            input,
            reader: Box::new(_ProcessReader {
                reader: BufReader::new(stdout)
            }),
            control: Box::new(_ProcessControl {
                child,
                process_tree,
                stderr_tail,
                stderr_thread: Some(stderr_thread),
                terminated: false
            }),
            limits
        })
    }

    pub(crate) fn spawn_with_protocol(
        protocol: ExtensionProtocol,
        command: ExtensionCommand,
        limits: ExtensionLimits
    ) -> io::Result<TransportParts> {
        protocol
            .validate()
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        Self::spawn(command, limits)
    }
}

struct _ProcessReader {
    reader: BufReader<ChildStdout>
}

impl FrameReader for _ProcessReader {
    fn read_frame(&mut self) -> Result<Option<Message>, FrameError> {
        read_frame(&mut self.reader)
    }
}

struct _ProcessControl {
    child: Child,
    process_tree: ProcessTree,
    stderr_tail: Arc<Mutex<VecDeque<u8>>>,
    stderr_thread: Option<JoinHandle<io::Result<()>>>,
    terminated: bool
}

impl TransportControl for _ProcessControl {
    fn check_running(&mut self) -> io::Result<Option<String>> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(None);
        };
        let stderr = self.stderr_tail();
        Ok(Some(if stderr.trim().is_empty() {
            format!("extension process exited with {status}")
        } else {
            format!("extension process exited with {status}; stderr: {stderr}")
        }))
    }

    fn terminate(&mut self) -> io::Result<()> {
        if self.terminated {
            return self.join_stderr();
        }
        let mut first_error = None;
        let child_exited = match self.child.try_wait() {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(error) => {
                first_error = Some(error);
                false
            }
        };
        if let Err(error) = self.process_tree.terminate(self.child.id())
            && first_error.is_none()
        {
            first_error = Some(error);
        }
        if !child_exited
            && let Err(error) = self.child.kill()
            && error.kind() != io::ErrorKind::InvalidInput
            && first_error.is_none()
        {
            first_error = Some(error);
        }
        if !child_exited {
            match self.child.wait() {
                Ok(_) => self.terminated = true,
                Err(error) if first_error.is_none() => first_error = Some(error),
                Err(_) => {}
            }
        } else {
            self.terminated = true;
        }
        if let Err(error) = self.join_stderr() {
            first_error.get_or_insert(error);
        }
        first_error.map_or(Ok(()), Err)
    }

    fn wait_exit(
        &mut self,
        check_shutdown: &mut dyn FnMut() -> Result<(), SupervisorError>
    ) -> Result<Option<ExitStatus>, SupervisorError> {
        let status = loop {
            check_shutdown()?;
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        while !self.process_tree.is_empty(self.child.id())? {
            check_shutdown()?;
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(Some(status))
    }

    fn stderr_tail(&self) -> String {
        let mut bytes = self
            .stderr_tail
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        String::from_utf8_lossy(bytes.make_contiguous()).into_owned()
    }

    fn join_stderr(&mut self) -> io::Result<()> {
        if let Some(thread) = self.stderr_thread.take() {
            match thread.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => return Err(error),
                Err(_) => return Err(io::Error::other("extension stderr reader panicked"))
            }
        }
        Ok(())
    }
}

fn _drain_stderr(
    mut stderr: impl Read,
    output: &Arc<Mutex<VecDeque<u8>>>,
    byte_limit: usize,
    source: &str
) -> io::Result<()> {
    let mut chunk = [0; 4096];
    loop {
        let read = match stderr.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Err(error) => {
                return Err(io::Error::other(format!(
                    "could not read extension stderr: {error}"
                )));
            }
            Ok(read) => read
        };
        tracing::info!(
            extension_process = source,
            message = %String::from_utf8_lossy(&chunk[..read]),
            "extension stderr"
        );
        if byte_limit == 0 {
            continue;
        }
        let mut tail = output.lock().unwrap_or_else(|error| error.into_inner());
        tail.extend(&chunk[..read]);
        while tail.len() > byte_limit {
            tail.pop_front();
        }
    }
}

fn _cleanup_failed_spawn(child: &mut Child, process_tree: Option<&ProcessTree>) {
    if let Some(tree) = process_tree
        && let Err(error) = tree.terminate(child.id())
    {
        tracing::error!(%error, "could not terminate extension containment after spawn failure");
    }
    let _ = child.kill();
    let _ = child.wait();
}
