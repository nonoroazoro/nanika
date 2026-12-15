use serde::{Deserialize, Serialize};

/// Semantic artwork or an opaque icon in the owning extension's cache.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ViewItemIcon {
    Chat,
    Terminal,
    Back,
    Next,
    Text,
    Files,
    Image,
    Package { path: String },
    Native(crate::IconReference)
}

impl ViewItemIcon {
    pub(crate) fn validate(&self, field: &str) -> Result<(), String> {
        if let Self::Package { path } = self
            && !crate::is_valid_package_icon_path(path)
        {
            return Err(format!("{field} package icon path is invalid"));
        }
        if let Self::Native(reference) = self
            && !reference.is_valid()
        {
            return Err(format!("{field} reference is invalid"));
        }
        Ok(())
    }
}
