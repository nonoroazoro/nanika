use std::path::PathBuf;

/// Provider-owned session address. Restoring preserves its original working directory.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionLocator {
    pub session_id: String,
    pub directory: PathBuf
}

impl SessionLocator {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.session_id.is_empty()
            || self.session_id.len() > 128
            || self.session_id.chars().any(char::is_control)
        {
            return Err("Native session identity is invalid.");
        }
        if !self.directory.is_absolute()
            || self
                .directory
                .to_str()
                .is_none_or(|path| path.len() > 4096 || path.contains('\0'))
        {
            return Err("Native session directory is invalid.");
        }
        Ok(())
    }
}
