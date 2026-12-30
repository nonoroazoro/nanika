use serde::{Deserialize, Serialize};

/// Host-managed visibility and confirmation overrides for one declared extension command.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandPreference {
    #[serde(default = "_default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub require_confirmation: Option<bool>
}

impl CommandPreference {
    /// Returns true when the override matches the command's manifest defaults.
    pub fn is_default(&self, confirmable: bool) -> bool {
        self.enabled && self.require_confirmation.unwrap_or(confirmable) == confirmable
    }

    /// Resolves the effective confirmation requirement for a command with the given capability.
    pub fn effective_require_confirmation(&self, confirmable: bool) -> bool {
        if confirmable {
            self.require_confirmation.unwrap_or(true)
        } else {
            false
        }
    }
}

impl Default for CommandPreference {
    fn default() -> Self {
        Self {
            enabled: true,
            require_confirmation: None
        }
    }
}

const fn _default_true() -> bool {
    true
}
