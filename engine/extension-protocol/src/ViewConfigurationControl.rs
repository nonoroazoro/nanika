use serde::{Deserialize, Serialize};

/// Explicit configuration entry point owned by the host, scoped to the current extension view.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewConfigurationControl {
    pub title: crate::LocalizedText,
    /// None opens Settings; a key selects one directory for that declared preference.
    pub directory_key: Option<String>
}

impl ViewConfigurationControl {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(key) = &self.directory_key {
            crate::view::validate_id("configuration directory key", key)?;
        }
        Ok(())
    }
}
