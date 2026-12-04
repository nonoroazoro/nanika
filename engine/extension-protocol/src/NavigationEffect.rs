use serde::{Deserialize, Serialize};

use crate::View;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NavigationEffect {
    None,
    /// Hide the launcher while retaining the navigation stack and extension views.
    Dismiss,
    Pop,
    /// Retain one existing route owned by this extension as its sole active route, closing
    /// every other route from the same extension instance while keeping the target's identity,
    /// input authority and retained presentation state.
    Promote {
        view_id: String
    },
    Push {
        view_id: String,
        revision: u64,
        view: Box<View>
    }
}

impl NavigationEffect {
    pub fn validate(&self) -> Result<(), String> {
        let view_id = match self {
            Self::Push {
                view_id,
                revision,
                view
            } => {
                validate_view_revision(*revision)?;
                view.validate()?;
                view_id
            }
            Self::Promote { view_id } => view_id,
            _ => return Ok(())
        };
        if view_id.is_empty()
            || view_id.len() > 128
            || view_id
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
        {
            return Err("extension view id is invalid".to_owned());
        }
        Ok(())
    }
}

/// Revisions cross the JSON bridge to JavaScript and must retain exact identity there.
pub fn validate_view_revision(revision: u64) -> Result<(), String> {
    if revision == 0 || revision > crate::MAX_MESSAGE_INTEGER as u64 {
        return Err("extension view revision must be a positive JSON-safe integer".to_owned());
    }
    Ok(())
}
