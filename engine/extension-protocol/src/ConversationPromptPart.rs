use serde::{Deserialize, Serialize};

/// Ordered prompt content. The provider adapter decides how a file reference is encoded.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ConversationPromptPart {
    Text {
        text: String
    },
    File {
        id: String,
        name: String,
        path: String,
        size: u64,
        image: bool
    }
}

impl ConversationPromptPart {
    pub fn display_text(&self) -> &str {
        match self {
            Self::Text { text } => text,
            Self::File { name, .. } => name
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Text { text } => crate::view::validate_text("prompt text", text, 32768, true),
            Self::File {
                id,
                name,
                path,
                size,
                ..
            } => {
                crate::view::validate_id("attachment id", id)?;
                crate::view::validate_text("attachment name", name, 255, false)?;
                if *size > crate::MAX_MESSAGE_INTEGER as u64 {
                    return Err("attachment size exceeds protocol bounds".into());
                }
                if path.len() > 4096
                    || path.chars().any(char::is_control)
                    || !std::path::Path::new(path).is_absolute()
                {
                    return Err("attachment path must be an absolute local path".into());
                }
                Ok(())
            }
        }
    }
}
