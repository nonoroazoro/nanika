use std::io;
use std::path::{Path, PathBuf};

/// A preliminary filesystem candidate, not proof of provider identity or readiness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableCandidate {
    /// Preserve the selected path: resolving a shim before launch can change its behavior.
    pub launch_path: PathBuf,
    /// Used only for installation identity comparisons, never as a replacement launch path.
    pub canonical_path: PathBuf
}

impl ExecutableCandidate {
    /// Inspect an explicit absolute path without searching for a replacement installation.
    /// Callers must still probe the provider and retain the selected launch environment.
    pub fn inspect(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "executable path must be absolute"
            ));
        }
        let metadata = std::fs::metadata(path)?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "executable path must identify a regular file"
            ));
        }
        crate::adapter::validate_executable_candidate(path, &metadata)?;
        Ok(Self {
            launch_path: path.to_owned(),
            canonical_path: std::fs::canonicalize(path)?
        })
    }
}
