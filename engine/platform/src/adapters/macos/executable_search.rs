use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

pub(crate) fn executable_names(command: &str, _extensions: &OsStr) -> io::Result<Vec<String>> {
    Ok(vec![command.to_owned()])
}

pub(crate) fn executable_fallback_directories(home: &Path) -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    paths.extend(
        [
            ".local/bin",
            ".npm-global/bin",
            ".volta/bin",
            ".bun/bin",
            ".cargo/bin",
            ".local/share/mise/shims",
            ".asdf/shims"
        ]
        .map(|path| home.join(path))
    );
    paths
}

pub(crate) fn shell_lookup_command(
    shell: &Path,
    command: &str,
    home: &Path
) -> io::Result<Option<std::process::Command>> {
    let mut process = std::process::Command::new(shell);
    match shell.file_name().and_then(|name| name.to_str()) {
        Some("zsh") => {
            process.args([
                "+m",
                "-ilc",
                "printf '\\0nanika-lookup-v1\\0%s\\0%s\\0' \"$(whence -p -- \"$1\")\" \"$PATH\"",
                "nanika-lookup",
                command
            ]);
        }
        Some("bash") => {
            process.args([
                "-ilc",
                "printf '\\0nanika-lookup-v1\\0%s\\0%s\\0' \"$(type -P -- \"$1\")\" \"$PATH\"",
                "nanika-lookup",
                command
            ]);
        }
        Some("fish") => {
            process.args(["-ilc", "set -l candidate (command -s -- $argv[1]); printf '\\0nanika-lookup-v1\\0%s\\0%s\\0' \"$candidate\" (string join : -- $PATH)", command]);
        }
        _ => return Ok(None)
    }
    process.current_dir(home).stdin(std::process::Stdio::null());
    Ok(Some(process))
}

/// Finder need not inherit SHELL. Read the effective user's configured login shell.
pub(crate) fn login_shell() -> io::Result<Option<PathBuf>> {
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    let mut capacity = 16_384;
    loop {
        let mut buffer = vec![0u8; capacity];
        let mut record = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut result = std::ptr::null_mut();
        // getpwuid_r initializes record and places its strings in our live buffer on success.
        let status = unsafe {
            libc::getpwuid_r(
                libc::geteuid(),
                record.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut result
            )
        };
        if status == libc::ERANGE && capacity < 65_536 {
            capacity *= 2;
            continue;
        }
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        if result.is_null() {
            return Ok(None);
        }
        // A successful non-null result identifies the initialized record above.
        let record = unsafe { record.assume_init() };
        if record.pw_shell.is_null() {
            return Ok(None);
        }
        // The successful POSIX lookup guarantees a NUL-terminated string owned by buffer.
        let bytes = unsafe { CStr::from_ptr(record.pw_shell) }.to_bytes();
        if bytes.is_empty() {
            return Ok(None);
        }
        let path = PathBuf::from(OsStr::from_bytes(bytes));
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "login shell is not absolute"
            ));
        }
        return Ok(Some(path));
    }
}
