use std::path::PathBuf;

/// Resolved extension data and cache roots supplied by the host supervisor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePaths {
    pub data_root: PathBuf,
    pub cache_root: PathBuf
}

impl RuntimePaths {
    /// Parses `--data-root=<abs>` and `--cache-root=<abs>` from process CLI arguments.
    pub fn from_env() -> Result<Self, String> {
        Self::from_args(std::env::args().skip(1))
    }

    /// Parses `--data-root=<abs>` and `--cache-root=<abs>` from explicit arguments.
    pub fn from_args(arguments: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut data_root = None;
        let mut cache_root = None;
        for argument in arguments {
            if let Some(value) = argument.strip_prefix("--data-root=") {
                data_root = Some(_absolute_path(value, "data root")?);
            } else if let Some(value) = argument.strip_prefix("--cache-root=") {
                cache_root = Some(_absolute_path(value, "cache root")?);
            } else {
                return Err(format!("unsupported extension argument: {argument}"));
            }
        }
        Ok(Self {
            data_root: data_root.ok_or_else(|| "extension data root is missing".to_owned())?,
            cache_root: cache_root.ok_or_else(|| "extension cache root is missing".to_owned())?
        })
    }

    /// Returns a durable file path inside [`Self::data_root`].
    pub fn data_file(&self, file_name: &str) -> PathBuf {
        self.data_root.join(file_name)
    }

    /// Returns a durable subdirectory path inside [`Self::data_root`].
    pub fn data_subdir(&self, name: &str) -> PathBuf {
        self.data_root.join(name)
    }

    /// Returns a rebuildable cache file path inside [`Self::cache_root`].
    pub fn cache_file(&self, file_name: &str) -> PathBuf {
        self.cache_root.join(file_name)
    }

    /// Returns a rebuildable cache subdirectory path inside [`Self::cache_root`].
    pub fn cache_subdir(&self, name: &str) -> PathBuf {
        self.cache_root.join(name)
    }

    /// Returns the shared icon cache directory inside [`Self::cache_root`].
    pub fn icon_root(&self) -> PathBuf {
        self.cache_subdir("icons")
    }
}

fn _absolute_path(value: &str, label: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!("extension {label} must be absolute"));
    }
    Ok(path)
}
