use serde::{Deserialize, Serialize};

/// Stable presentation identity, independent of its translated title.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PresentationGroup {
    pub id: String,
    pub title: crate::LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub icon: Option<crate::ViewItemIcon>
}

impl PresentationGroup {
    /// Reject conflicting labels within one admitted package or view publication.
    pub fn validate_definitions<'a>(
        groups: impl IntoIterator<Item = &'a Self>
    ) -> Result<(), String> {
        let mut definitions = std::collections::BTreeMap::new();
        for group in groups {
            group.validate()?;
            if let Some(previous) = definitions.insert(&group.id, (&group.title, &group.icon))
                && previous != (&group.title, &group.icon)
            {
                return Err("conflicting presentation group definitions for the same id".into());
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
        Self::validate_id(&self.id)?;
        self.title.validate_literals(|_| Ok(()))?;
        if let Some(icon) = &self.icon {
            icon.validate("presentation group icon")?;
        }
        Ok(())
    }

    /// Validate a presentation group identifier shared by group definitions and quick menus.
    pub fn validate_id(id: &str) -> Result<(), String> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return Err("presentation group id is invalid".into());
        }
        Ok(())
    }
}
