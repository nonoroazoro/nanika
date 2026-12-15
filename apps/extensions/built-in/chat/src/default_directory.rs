use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ALLOCATION_SEQ: AtomicU64 = AtomicU64::new(0);

/// Allocates a unique ephemeral path without synchronous directory I/O; `SessionWorker` materializes it.
pub(crate) fn allocate(root: &Path) -> std::io::Result<PathBuf> {
    if !root.is_absolute() {
        return Err(std::io::Error::other(
            "The temporary directory is unavailable."
        ));
    }
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_nanos();
    let seq = NEXT_ALLOCATION_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(root.join(format!("nanika-chat-{}-{time}-{seq}", std::process::id())))
}

/// Each accepted default choice gets a fresh directory; native locators own subsequent reuse.
#[cfg(test)]
pub(crate) fn create(root: &Path) -> std::io::Result<PathBuf> {
    if !root.is_absolute() || !root.is_dir() {
        return Err(std::io::Error::other(
            "The temporary directory is unavailable."
        ));
    }
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_nanos();
    for attempt in 0..16 {
        let directory = root.join(format!(
            "nanika-chat-{}-{time}-{attempt}",
            std::process::id()
        ));
        match std::fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error)
        }
    }
    Err(std::io::Error::other(
        "A new temporary working directory could not be created."
    ))
}

/// Returns whether `name` matches an ephemeral directory owned by Chat.
pub(crate) fn is_ephemeral_name(name: &str) -> bool {
    name.strip_prefix("nanika-chat-").is_some_and(|suffix| {
        let parts: Vec<_> = suffix.split('-').collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// Restore only directories owned by this extension. Never recreate a user's missing project.
pub(crate) fn restore(root: &Path, directory: &Path) -> std::io::Result<()> {
    if directory.is_dir() {
        return Ok(());
    }
    if directory == root && root.is_absolute() {
        return std::fs::create_dir_all(root);
    }
    let owned = directory.parent() == Some(root)
        && directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(is_ephemeral_name);
    if owned && root.is_absolute() {
        std::fs::create_dir_all(root)?;
        match std::fs::create_dir(directory) {
            Ok(()) => return Ok(()),
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists && directory.is_dir() =>
            {
                return Ok(());
            }
            Err(error) => return Err(error)
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!(
            "The conversation's working folder is unavailable: {}",
            directory.display()
        )
    ))
}

#[cfg(test)]
#[path = "../tests/default_directory.rs"]
mod tests;
