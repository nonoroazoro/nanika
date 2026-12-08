use nanika_host::{OperationError, OperationErrorCode as Code};
use serde::Deserialize;

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Deserialize)]
#[serde(
    tag = "surface",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum LocalizationResourceRequest {
    Settings {
        session_id: u64,
        scope: nanika_host::ExtensionResourceScope
    },
    Launcher {
        session_id: u64,
        instance_id: u64,
        scope: nanika_host::ExtensionResourceScope
    }
}

impl LocalizationResourceRequest {
    pub(crate) fn authorize_session_ids(
        &self,
        settings_session: Option<u64>,
        authorize_launcher: impl FnOnce(u64) -> Result<(), OperationError>
    ) -> Result<(), OperationError> {
        match self {
            Self::Settings { session_id, .. } => {
                if *session_id == 0 || settings_session != Some(*session_id) {
                    return Err(OperationError::new(Code::SessionUnavailable));
                }
                Ok(())
            }
            Self::Launcher { session_id, .. } => authorize_launcher(*session_id)
        }
    }
}

#[cfg(test)]
#[path = "../../tests/localization/LocalizationResourceRequest.rs"]
mod tests;
