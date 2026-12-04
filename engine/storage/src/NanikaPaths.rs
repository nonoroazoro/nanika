use std::path::{Path, PathBuf};

use nanika_foundation::PRODUCT_NAME;

#[derive(Debug, Clone)]
pub struct NanikaPaths {
    app_data_root: PathBuf,
    cache_root: PathBuf
}

impl NanikaPaths {
    pub fn discover() -> Option<Self> {
        nanika_platform::product_paths(PRODUCT_NAME)
            .map(|paths| Self::from_roots(paths.app_data_root(), paths.cache_root()))
    }

    pub fn from_roots(app_data_root: impl Into<PathBuf>, cache_root: impl Into<PathBuf>) -> Self {
        Self {
            app_data_root: app_data_root.into(),
            cache_root: cache_root.into()
        }
    }

    pub fn app_data_root(&self) -> &Path {
        &self.app_data_root
    }

    pub fn cache_root(&self) -> &Path {
        &self.cache_root
    }

    pub fn database_dir(&self) -> PathBuf {
        self.app_data_root.join("databases")
    }

    pub fn host_database(&self) -> PathBuf {
        self.database_dir().join("nanika.db")
    }

    /// Paths are derived only from a validated host-owned extension identity.
    pub fn extension_data_root(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Self::_extension_root(&self.extension_data_dir(), extension_id)
    }

    pub fn extension_cache_root(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Self::_extension_root(&self.cache_root.join("extensions"), extension_id)
    }

    pub fn extension_state_database(&self, extension_id: &str) -> std::io::Result<PathBuf> {
        Ok(self.extension_data_root(extension_id)?.join("state.db"))
    }

    pub fn extension_data_dir(&self) -> PathBuf {
        self.app_data_root.join("extension-data")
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
