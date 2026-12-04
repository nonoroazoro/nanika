use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// Only pending requests are published. Removing a request revokes its decision authority.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationPermission {
    pub id: String,
    pub description: crate::LocalizedText,
    /// Verbatim consent details, independent of translated interface copy.
    pub details: Option<String>,
    pub options: Vec<crate::ConversationPermissionOption>
}

impl ConversationPermission {
    pub(crate) fn validate(&self) -> Result<(), String> {
        crate::view::validate_id("conversation permission id", &self.id)?;
        if self.options.is_empty() || self.options.len() > 16 {
            return Err("conversation permission option count is invalid".into());
        }
        if let Some(details) = &self.details {
            crate::view::validate_text("conversation permission details", details, 2048, false)?;
        }
        let mut ids = HashSet::new();
        for option in &self.options {
            crate::view::validate_id("conversation permission option id", &option.id)?;
            if !ids.insert(&option.id) {
                return Err("conversation permission option ids must be unique".into());
            }
        }
        Ok(())
    }
}
