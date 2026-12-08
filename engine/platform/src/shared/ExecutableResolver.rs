use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::executable_search::{ExecutableSearchError, executable_search_paths_internal};
use crate::{ExecutableCandidate, ShellExecutable, executable_shell_lookup};
use crate::{ExecutableResolution, ProcessProbe, ResolvedExecutable};

/// Worker-owned discovery snapshot. Refresh replaces this snapshot rather than
/// mutating the process environment or another provider's active launch state.
pub struct ExecutableResolver {
    pub home: PathBuf,
    pub shell: Option<PathBuf>,
    pub search_path: OsString,
    pub path_extensions: OsString
}

impl ExecutableResolver {
    pub fn resolve(
        &self,
        command: &str,
        explicit: Option<&Path>,
        should_cancel: impl Fn() -> bool
    ) -> io::Result<ExecutableResolution> {
        if should_cancel() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "discovery cancelled"
            ));
        }
        // An invalid override is an error, never an invitation to choose another CLI.
        if let Some(path) = explicit {
            return Ok(ExecutableResolution {
                installations: vec![ResolvedExecutable {
                    candidate: ExecutableCandidate::inspect(path)?,
                    search_path: self.search_path.clone()
                }],
                diagnostics: Vec::new()
            });
        }
        let mut result = ExecutableResolution::default();
        let fallback = match executable_search_paths_internal(
            command,
            &self.search_path,
            &self.home,
            &self.path_extensions
        ) {
            Ok(paths) => paths,
            Err(ExecutableSearchError::InvalidRequest) => {
                return Err(ExecutableSearchError::InvalidRequest.into());
            }
            Err(ExecutableSearchError::Environment(error)) => {
                result
                    .diagnostics
                    .push(format!("PATH fallback skipped: {error}"));
                Vec::new()
            }
        };
        let shell = match &self.shell {
            Some(shell) => Some(shell.clone()),
            None => match crate::adapter::login_shell() {
                Ok(shell) => shell,
                Err(error) => {
                    result
                        .diagnostics
                        .push(format!("login shell lookup failed: {error}"));
                    None
                }
            }
        };
        if let Some(shell) = &shell {
            match self._shell(shell, command, &should_cancel) {
                Ok(Some(executable)) => result.installations.push(executable),
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => result
                    .diagnostics
                    .push(format!("shell lookup failed: {error}"))
            }
        }
        for path in fallback {
            if should_cancel() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "discovery cancelled"
                ));
            }
            if result
                .installations
                .iter()
                .any(|entry| entry.candidate.launch_path == path)
            {
                continue;
            }
            match ExecutableCandidate::inspect(&path) {
                Ok(candidate) => result.installations.push(ResolvedExecutable {
                    candidate,
                    search_path: self.search_path.clone()
                }),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => result
                    .diagnostics
                    .push(format!("{}: {error}", path.display()))
            }
        }
        Ok(result)
    }

    fn _shell(
        &self,
        shell: &Path,
        name: &str,
        should_cancel: &impl Fn() -> bool
    ) -> io::Result<Option<ResolvedExecutable>> {
        let Some(mut command) = executable_shell_lookup(shell, name, &self.home)? else {
            return Ok(None);
        };
        command
            .env("HOME", &self.home)
            .env("PATH", &self.search_path);
        let output = ProcessProbe::run(command, Duration::from_secs(5), should_cancel)?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "shell exited with {}",
                output.status
            )));
        }
        ShellExecutable::parse(&output.stdout)?
            .map(|answer| {
                Ok(ResolvedExecutable {
                    candidate: ExecutableCandidate::inspect(&answer.path)?,
                    search_path: answer.search_path
                })
            })
            .transpose()
    }
}
