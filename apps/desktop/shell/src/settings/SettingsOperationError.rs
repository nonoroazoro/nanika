use nanika_host::{ConfigurationSaveError, OperationError};
use serde::Serialize;

/// Tagged command rejection preserving configuration facts across Launcher and Settings.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "category", content = "error", rename_all = "camelCase")]
pub(crate) enum SettingsOperationError {
    Configuration(ConfigurationSaveError),
    Operation(OperationError)
}

impl From<ConfigurationSaveError> for SettingsOperationError {
    fn from(error: ConfigurationSaveError) -> Self {
        Self::Configuration(error)
    }
}

impl From<OperationError> for SettingsOperationError {
    fn from(error: OperationError) -> Self {
        Self::Operation(error)
    }
}
