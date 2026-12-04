use serde::{Deserialize, Serialize};

/// A published composer or rename control. Drafts belong to the host and are never published.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationTextInput {
    pub id: String,
    pub action_id: String,
    pub placeholder: crate::LocalizedText,
    /// Provider-supported command prefixes. The host only completes text; the extension executes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub completions: Option<Vec<String>>,
    pub max_chars: u32
}

impl ConversationTextInput {
    pub(crate) fn validate(&self, maximum: u32, actions: &[crate::Action]) -> Result<(), String> {
        crate::view::validate_id("conversation input id", &self.id)?;
        if self.max_chars == 0 || self.max_chars > maximum {
            return Err("conversation input limit is invalid".into());
        }
        if self
            .completions
            .as_ref()
            .is_some_and(|values| values.len() > 64)
            || self.completions.iter().flatten().any(|value| {
                value.len() > 128 || !value.starts_with('/') || value.chars().any(char::is_control)
            })
        {
            return Err("conversation completions are invalid".into());
        }
        let mut unique = std::collections::HashSet::new();
        if self
            .completions
            .iter()
            .flatten()
            .any(|value| !unique.insert(value))
        {
            return Err("conversation completions must be unique".into());
        }
        let action = actions
            .iter()
            .find(|action| action.id == self.action_id)
            .ok_or("conversation input action is not published")?;
        // Text submission is explicit intent. A second confirmation would detach it from its draft.
        if action.confirmation_title.is_some() {
            return Err("conversation text input cannot require action confirmation".into());
        }
        Ok(())
    }
}
