use std::collections::BTreeMap;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::{CONFIG_FORMAT_VERSION, ConfigStore};

/// Synchronized enablement preferences for built-in and external extensions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtensionRegistryConfig {
    pub format_version: u32,
    #[serde(default)]
    pub extensions: BTreeMap<String, bool>
}

impl ExtensionRegistryConfig {
    pub fn load(store: &ConfigStore) -> Result<Self, String> {
        let options = store
            .options(store.extensions_file())
            .map_err(|error| error.to_string())?;
        let values = options.get("extensions", BTreeMap::<String, serde_json::Value>::new());
        let mut config = Self::default();
        for (id, value) in values {
            if nanika_foundation::is_valid_extension_id(&id)
                && let Some(enabled) = value.as_bool()
            {
                config.extensions.insert(id, enabled);
            } else {
                tracing::warn!(%id, "invalid extension enablement; using default");
            }
        }
        Ok(config)
    }

    pub(crate) fn _save(&self, store: &ConfigStore) -> Result<(), String> {
        self.validate()?;
        let path = store.extensions_file();
        let current = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {
                let stored = store
                    .load::<Self>(&path)
                    .ok()
                    .filter(|stored| stored.validate().is_ok());
                if stored.is_none() {
                    return store.save(&path, self).map_err(|error| error.to_string());
                }
                stored
            }
            Ok(_) => {
                return Err(format!(
                    "extension registry path is not a file: {}",
                    path.display()
                ));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.to_string())
        };
        if let Some(current) = current {
            let mut updates = self
                .extensions
                .iter()
                .filter(|(extension_id, enabled)| {
                    current.extensions.get(*extension_id) != Some(*enabled)
                })
                .map(|(extension_id, enabled)| {
                    (
                        extension_id.clone(),
                        Some(serde_json::Value::Bool(*enabled))
                    )
                })
                .collect::<Vec<_>>();
            updates.extend(
                current
                    .extensions
                    .keys()
                    .filter(|extension_id| !self.extensions.contains_key(*extension_id))
                    .map(|extension_id| (extension_id.clone(), None))
            );
            store
                .update_object::<Self>(&path, "extensions", updates, Self::validate)
                .map(|_| ())
                .map_err(|error| error.to_string())
        } else {
            store
                .update::<Self>(
                    &path,
                    [
                        (
                            "formatVersion".to_owned(),
                            serde_json::Value::from(self.format_version)
                        ),
                        (
                            "extensions".to_owned(),
                            serde_json::to_value(&self.extensions)
                                .map_err(|error| error.to_string())?
                        )
                    ],
                    Self::validate
                )
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
    }

    pub fn is_enabled(&self, extension_id: &str) -> bool {
        self.extensions.get(extension_id).copied().unwrap_or(true)
    }

    pub(crate) fn set_enabled(&mut self, extension_id: impl Into<String>, enabled: bool) {
        self.extensions.insert(extension_id.into(), enabled);
    }

    pub(crate) fn remove(&mut self, extension_id: &str) {
        self.extensions.remove(extension_id);
    }

    fn validate(&self) -> Result<(), String> {
        if self.format_version != CONFIG_FORMAT_VERSION {
            return Err(format!(
                "unsupported extension registry format {}",
                self.format_version
            ));
        }
        if self
            .extensions
            .keys()
            .any(|id| !nanika_foundation::is_valid_extension_id(id))
        {
            return Err("extension registry contains an invalid extension id".to_owned());
        }
        Ok(())
    }
}

impl Default for ExtensionRegistryConfig {
    fn default() -> Self {
        Self {
            format_version: CONFIG_FORMAT_VERSION,
            extensions: BTreeMap::new()
        }
    }
}
