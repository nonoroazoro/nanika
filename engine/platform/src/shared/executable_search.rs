use std::collections::HashSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

const MAX_SEARCH_DIRECTORIES: usize = 256;
const MAX_ENVIRONMENT_BYTES: usize = 32_768;

/// Build bounded fallback candidates after the user's shell lookup.
/// This performs no filesystem traversal or process execution. Relative PATH entries
/// are excluded so a launcher's incidental working directory cannot select a CLI.
pub fn executable_search_paths(
    command: &str,
    path: &OsStr,
    home: &Path,
    path_extensions: &OsStr
) -> io::Result<Vec<PathBuf>> {
    if command.is_empty()
        || command.len() > 64
        || !command
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        || !home.is_absolute()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid executable search request"
        ));
    }
    if path.len() > MAX_ENVIRONMENT_BYTES || path_extensions.len() > MAX_ENVIRONMENT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable search environment exceeds its limit"
        ));
    }
    let mut seen_directories = HashSet::new();
    let mut directories = Vec::new();
    for directory in std::env::split_paths(path).filter(|path| path.is_absolute()) {
        if !seen_directories.insert(directory.clone()) {
            continue;
        }
        if directories.len() == MAX_SEARCH_DIRECTORIES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "too many executable search directories"
            ));
        }
        directories.push(directory);
    }
    let fallbacks = crate::adapter::executable_fallback_directories(home);
    let max_directories = MAX_SEARCH_DIRECTORIES + fallbacks.len();
    for directory in fallbacks {
        if seen_directories.insert(directory.clone()) {
            directories.push(directory);
        }
    }
    let names = crate::adapter::executable_names(command, path_extensions)?;
    let max_candidates = max_directories.saturating_mul(names.len().max(1));
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for directory in directories {
        for name in &names {
            let candidate = directory.join(name);
            if seen.insert(candidate.clone()) {
                if candidates.len() == max_candidates {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "too many executable search candidates"
                    ));
                }
                candidates.push(candidate);
            }
        }
    }
    Ok(candidates)
}

/// Construct a login-shell lookup without executing it. The caller must apply
/// process-tree supervision, an output budget and a cancellation deadline.
pub fn executable_shell_lookup(
    shell: &Path,
    command: &str,
    home: &Path
) -> io::Result<Option<std::process::Command>> {
    if !shell.is_absolute()
        || !home.is_absolute()
        || command.is_empty()
        || command.len() > 64
        || !command
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid shell lookup request"
        ));
    }
    crate::adapter::shell_lookup_command(shell, command, home)
}
