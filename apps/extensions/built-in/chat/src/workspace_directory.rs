use std::path::{Component, Path, PathBuf};

/// Allocates a unique workspace path without synchronous directory I/O; `SessionWorker` materializes it.
pub(crate) fn allocate(root: &Path) -> std::io::Result<PathBuf> {
    if !root.is_absolute() {
        return Err(std::io::Error::other(
            "The workspace root directory is unavailable."
        ));
    }
    Ok(root.join(uuid::Uuid::new_v4().to_string()))
}

/// Each accepted default choice gets a fresh directory; native locators own subsequent reuse.
#[cfg(test)]
pub(crate) fn create(root: &Path) -> std::io::Result<PathBuf> {
    if !root.is_absolute() || !root.is_dir() {
        return Err(std::io::Error::other(
            "The workspace root directory is unavailable."
        ));
    }
    for _ in 0..16 {
        let directory = allocate(root)?;
        match std::fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error)
        }
    }
    Err(std::io::Error::other(
        "A new workspace directory could not be created."
    ))
}

/// Returns whether `directory` is a direct child inside Chat's owned `workspaces` root.
/// Ownership is bound to the dedicated parent directory rather than filename patterns so format updates remain compatible.
pub(crate) fn is_owned(root: &Path, directory: &Path) -> bool {
    if !root.is_absolute() || !directory.is_absolute() {
        return false;
    }
    let Some(parent) = directory.parent() else {
        return false;
    };
    if !_paths_equal(parent, root) {
        return false;
    }
    let Some(name) = directory.file_name() else {
        return false;
    };
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// Restores missing directories only inside Chat's owned workspace root; never recreates a user's missing project.
pub(crate) fn restore(root: &Path, directory: &Path) -> std::io::Result<()> {
    if directory.is_dir() {
        return Ok(());
    }
    if is_owned(root, directory) {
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

fn _paths_equal(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        let mut left_components = left.components();
        let mut right_components = right.components();
        loop {
            match (left_components.next(), right_components.next()) {
                (None, None) => return true,
                (Some(a), Some(b)) => {
                    if !a
                        .as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
                    {
                        return false;
                    }
                }
                _ => return false
            }
        }
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

#[cfg(test)]
#[path = "../tests/workspace_directory.rs"]
mod tests;
