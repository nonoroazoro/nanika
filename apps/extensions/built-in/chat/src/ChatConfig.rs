use std::path::PathBuf;

use nanika_protocol::ExtensionConfiguration;

use crate::{Provider, ProviderSettings};

/// Complete validated preferences. Build a replacement before changing the live snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatConfig {
    pub directory: Option<PathBuf>,
    pub providers: Vec<ProviderSettings>
}

impl ChatConfig {
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Result<Self, String> {
        if configuration.values().len() != Provider::ALL.len() * 2 + 1 {
            return Err(
                "Chat configuration must contain exactly the declared provider preferences.".into()
            );
        }
        let providers = Provider::ALL
            .into_iter()
            .map(|provider| {
                let prefix = format!("chat.{}", provider.id());
                let enabled = configuration
                    .values()
                    .get(&format!("{prefix}.enabled"))
                    .and_then(serde_json::Value::as_bool)
                    .ok_or("Provider enablement must be a boolean.")?;
                let path = configuration
                    .values()
                    .get(&format!("{prefix}.executable"))
                    .and_then(serde_json::Value::as_str)
                    .ok_or("Executable override must be a string.")?;
                let executable = _executable(path)?;
                Ok(ProviderSettings {
                    provider,
                    enabled,
                    executable
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let directories = configuration
            .values()
            .get("chat.directory")
            .and_then(serde_json::Value::as_array)
            .filter(|values| values.len() <= 1)
            .ok_or("Choose at most one conversation directory.")?;
        let directory = directories
            .first()
            .map(|value| {
                let value = value
                    .as_str()
                    .ok_or("Conversation directory must be a path.")?;
                _executable(value)?
                    .ok_or_else(|| "Conversation directory must not be empty.".to_owned())
            })
            .transpose()?;
        Ok(Self {
            directory,
            providers
        })
    }
}

fn _executable(value: &str) -> Result<Option<PathBuf>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(value);
    if value.len() > 4_096 || value.contains('\0') || !path.is_absolute() {
        return Err("Executable override must be an absolute path of at most 4,096 bytes.".into());
    }
    // An unavailable absolute override remains user intent. Discovery must report its failure
    // rather than substituting another installation or deleting this preference.
    Ok(Some(path))
}
