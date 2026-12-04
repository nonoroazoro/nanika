use crate::session::SessionLocator;
use std::path::{Path, PathBuf};

/// The last selected native address, scoped to the selected CLI and native data root.
/// No title, transcript, credentials or visited-session collection belongs here.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedProviderSession {
    pub provider: crate::Provider,
    pub executable: PathBuf,
    pub data_root: PathBuf,
    pub session: SessionLocator
}

impl SavedProviderSession {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.session.validate()?;
        for path in [&self.executable, &self.data_root] {
            if !path.is_absolute()
                || path
                    .to_str()
                    .is_none_or(|value| value.len() > 4096 || value.contains('\0'))
            {
                return Err("Saved provider installation identity is invalid.");
            }
        }
        Ok(())
    }

    pub fn matches(&self, provider: crate::Provider, executable: &Path, data_root: &Path) -> bool {
        self.provider == provider && self.executable == executable && self.data_root == data_root
    }
}
