use std::path::{Path, PathBuf};

use nanika_foundation::PRODUCT_NAME;

#[derive(Debug, Clone)]
pub struct NanikaPaths {
    config_root: PathBuf,
    data_root: PathBuf,
    cache_root: PathBuf,
    logs_root: PathBuf,
    runtime_root: PathBuf
}

impl NanikaPaths {
    pub fn discover() -> Option<Self> {
        let home = nanika_platform::home_dir()?;
        let directory = format!(".{}", PRODUCT_NAME.to_ascii_lowercase());
        Some(Self::from_home(home.join(directory)))
    }

    pub fn from_home(home: impl AsRef<Path>) -> Self {
        let home = home.as_ref();
        Self {
            config_root: home.join("config"),
            data_root: home.join("data"),
            cache_root: home.join("cache"),
            logs_root: home.join("logs"),
            runtime_root: nanika_platform::ephemeral_runtime_dir(home)
        }
    }

    pub fn config_root(&self) -> &Path {
        &self.config_root
    }

    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    pub fn logs_root(&self) -> &Path {
        &self.logs_root
    }

    pub fn runtime_root(&self) -> &Path {
        &self.runtime_root
    }

    pub fn config_backups_dir(&self) -> PathBuf {
        self.cache_root().join("backups").join("config")
    }

    pub fn host_database(&self) -> PathBuf {
        self.data_root().join("host.db")
    }

    pub fn packages_dir(&self) -> PathBuf {
        self.data_root().join("packages")
    }

    /// Paths are derived only from a validated host-owned extension identity.
    pub fn extension_data_root(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Self::_extension_root(&self.extension_data_dir(), extension_id)
    }

    pub fn extension_cache_root(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Self::_extension_root(&self.cache_root().join("extensions"), extension_id)
    }

    pub fn extension_state_database(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Ok(self.extension_data_root(extension_id)?.join("state.db"))
    }

    pub fn extension_data_dir(&self) -> PathBuf {
        self.data_root().join("extensions")
    }

    fn _extension_root(root: &Path, extension_id: &str) -> std::io::Result<PathBuf> {
        if !crate::is_valid_extension_id(extension_id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid extension identity"
            ));
        }
        Ok(root.join(extension_id))
    }
}
