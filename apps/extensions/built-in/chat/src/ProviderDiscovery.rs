use std::io;
use std::process::Command;
use std::time::Duration;

use nanika_platform::{ExecutableResolver, ProcessProbe, ResolvedExecutable};

use crate::{ChatConfig, Provider, ProviderDetection, ProviderInstallation, ProviderSettings};

/// Run on an extension-owned worker. A scan is sequential, bounded and never launches a prompt.
/// Keep the returned launch path and PATH together; resolving a shim changes its behavior.
pub struct ProviderDiscovery {
    _resolver: ExecutableResolver
}

impl ProviderDiscovery {
    pub fn new(resolver: ExecutableResolver) -> Self {
        Self {
            _resolver: resolver
        }
    }

    /// A cancelled scan returns no publishable snapshot. Ordinary provider failures remain isolated.
    pub fn scan(
        &self,
        configuration: &ChatConfig,
        should_cancel: impl Fn() -> bool
    ) -> io::Result<Vec<ProviderInstallation>> {
        configuration
            .providers
            .iter()
            .map(|settings| self.detect(settings, &should_cancel))
            .collect()
    }

    pub fn detect(
        &self,
        settings: &ProviderSettings,
        should_cancel: impl Fn() -> bool
    ) -> io::Result<ProviderInstallation> {
        if should_cancel() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "discovery cancelled"
            ));
        }
        let mut result = ProviderInstallation {
            provider: settings.provider,
            executable: None,
            detection: ProviderDetection::Disabled
        };
        if !settings.enabled {
            return Ok(result);
        }
        let resolution = self._resolve(settings, &should_cancel);
        let resolution = match resolution {
            Ok(resolution) => resolution,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
            Err(error) => {
                result.detection = if settings.executable.is_some() {
                    ProviderDetection::InvalidOverride(_diagnostic(&error))
                } else {
                    ProviderDetection::Failed(_diagnostic(&error))
                };
                return Ok(result);
            }
        };
        // Probe the selected shell/PATH installation, never silently substitute a lower priority
        // executable when the selected program fails or reports another product's identity.
        let Some(executable) = resolution.installations.into_iter().next() else {
            result.detection = match resolution.diagnostics.first() {
                Some(reason) => ProviderDetection::Failed(reason.chars().take(512).collect()),
                None => ProviderDetection::NotInstalled
            };
            return Ok(result);
        };
        result.detection = match self._probe(settings.provider, &executable, &should_cancel) {
            Ok(detection) => detection,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => ProviderDetection::TimedOut,
            Err(error) => ProviderDetection::Failed(_diagnostic(&error))
        };
        result.executable = Some(executable);
        Ok(result)
    }

    fn _resolve(
        &self,
        settings: &ProviderSettings,
        should_cancel: &impl Fn() -> bool
    ) -> io::Result<nanika_platform::ExecutableResolution> {
        let mut resolution = self._resolver.resolve(
            settings.provider.executable_name(),
            settings.executable.as_deref(),
            should_cancel
        )?;
        // Provider-owned locations follow shell/PATH resolution and never replace an override.
        // These paths are verified against the macOS Tinycast catalog, not Windows installers.
        if cfg!(target_os = "macos")
            && settings.executable.is_none()
            && resolution.installations.is_empty()
        {
            let relative = match settings.provider {
                Provider::Claude => Some(".claude/local/claude"),
                Provider::Grok => Some(".grok/bin/grok"),
                _ => None
            };
            if let Some(relative) = relative {
                match self._resolver.resolve(
                    settings.provider.executable_name(),
                    Some(&self._resolver.home.join(relative)),
                    should_cancel
                ) {
                    Ok(found) => resolution.installations.extend(found.installations),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                    Err(error) => resolution.diagnostics.push(_diagnostic(&error))
                }
            }
        }
        Ok(resolution)
    }

    fn _probe(
        &self,
        provider: Provider,
        executable: &ResolvedExecutable,
        should_cancel: &impl Fn() -> bool
    ) -> io::Result<ProviderDetection> {
        let version = self._output(executable, "--version", should_cancel)?;
        let identity = match provider {
            Provider::Codex => version.trim().starts_with("codex-cli "),
            Provider::Claude => version.trim().ends_with("(Claude Code)"),
            Provider::Grok | Provider::OpenCode | Provider::Cursor => {
                let help = self._output(executable, "--help", should_cancel)?;
                match provider {
                    Provider::Grok => help.contains("Grok Build"),
                    Provider::OpenCode => help.contains("opencode acp"),
                    Provider::Cursor => help.lines().any(|line| line.trim() == "Cursor Agent"),
                    _ => unreachable!()
                }
            }
        };
        if !identity {
            return Ok(ProviderDetection::WrongExecutable);
        }
        Ok(match _version(&version) {
            Some(version) => ProviderDetection::Detected { version },
            None => ProviderDetection::InvalidVersion
        })
    }

    fn _output(
        &self,
        executable: &ResolvedExecutable,
        argument: &str,
        should_cancel: &impl Fn() -> bool
    ) -> io::Result<String> {
        let mut command = Command::new(&executable.candidate.launch_path);
        command
            .arg(argument)
            .current_dir(&self._resolver.home)
            .env("PATH", &executable.search_path)
            .env("NO_COLOR", "1")
            .env("TERM", "dumb");
        let output = ProcessProbe::run(command, Duration::from_secs(5), should_cancel)?;
        if !output.status.success() {
            // Do not turn arbitrary CLI stderr into persisted diagnostics or infer sign-out from it.
            return Err(io::Error::other(format!(
                "CLI {argument} exited with {}",
                output.status
            )));
        }
        String::from_utf8(output.stdout)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "CLI output is not UTF-8"))
    }
}

fn _diagnostic(error: &io::Error) -> String {
    error.to_string().chars().take(512).collect()
}

fn _version(output: &str) -> Option<String> {
    if output.len() > 1024 || output.trim().lines().count() != 1 {
        return None;
    }
    let mut versions = output.split_whitespace().filter(|word| {
        word.len() <= 128
            && word.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && word
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
            && word.split(['-', '+']).next().is_some_and(|core| {
                let parts: Vec<_> = core.split('.').collect();
                parts.len() == 3
                    && parts.iter().all(|part| {
                        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
                    })
            })
    });
    let version = versions.next()?;
    versions.next().is_none().then(|| version.to_owned())
}
