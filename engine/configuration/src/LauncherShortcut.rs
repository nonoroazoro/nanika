use serde::{Deserialize, Serialize};

/// An absent key needs onboarding. Explicit null means the user chose tray-only access.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum LauncherShortcut {
    Bound(String),
    Disabled,
    #[default]
    #[serde(skip)]
    Unconfigured
}

impl LauncherShortcut {
    pub fn is_unconfigured(&self) -> bool {
        matches!(self, Self::Unconfigured)
    }

    pub fn binding(&self) -> Option<&str> {
        match self {
            Self::Bound(value) => Some(value),
            Self::Disabled | Self::Unconfigured => None
        }
    }
}
