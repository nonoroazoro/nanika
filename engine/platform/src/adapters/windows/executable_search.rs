use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) fn executable_names(command: &str, extensions: &OsStr) -> io::Result<Vec<String>> {
    let extensions = extensions.to_str().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "PATHEXT is not valid Unicode")
    })?;
    let extensions = if extensions.is_empty() {
        ".COM;.EXE;.BAT;.CMD"
    } else {
        extensions
    };
    // Only launch formats supported by the native process adapter are candidates.
    let mut names = Vec::new();
    for extension in extensions.split(';') {
        let extension = extension.to_ascii_lowercase();
        if [".com", ".exe", ".bat", ".cmd"].contains(&extension.as_str()) {
            let name = format!("{command}{extension}");
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

pub(crate) fn executable_fallback_directories(home: &Path) -> Vec<PathBuf> {
    [
        ".local/bin",
        ".bun/bin",
        ".cargo/bin",
        "AppData/Roaming/npm",
        "AppData/Local/Microsoft/WinGet/Links"
    ]
    .map(|path| home.join(path))
    .to_vec()
}

pub(crate) fn shell_lookup_command(
    _shell: &Path,
    _command: &str,
    _home: &Path
) -> io::Result<Option<std::process::Command>> {
    // Native Windows discovery uses PATH/PATHEXT, not Unix login-shell scripts.
    Ok(None)
}

/// Windows executable discovery uses PATH/PATHEXT rather than a POSIX login shell.
pub(crate) fn login_shell() -> io::Result<Option<PathBuf>> {
    Ok(None)
}
