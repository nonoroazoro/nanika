use serde::{Deserialize, Serialize};

use crate::{ConfigStore, LauncherShortcut};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LauncherPreferences {
    #[cfg_attr(feature = "typescript", ts(type = "1"))]
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "LauncherShortcut::is_unconfigured")]
    #[cfg_attr(feature = "typescript", ts(as = "Option<String>", optional = nullable))]
    pub launcher_shortcut: LauncherShortcut,
    pub theme: ThemePreference,
    #[serde(default)]
    pub language: nanika_localization::LanguagePreference,
    pub hide_on_blur: bool
}

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreference {
    System,
    Light,
    Dark
}

impl LauncherPreferences {
    pub const DEFAULT_SHORTCUT: &str = "Alt+Space";

    pub fn load(store: &ConfigStore) -> Result<Self, String> {
        let options = store
            .options(store.config_file())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            format_version: crate::CONFIG_FORMAT_VERSION,
            launcher_shortcut: if options.contains("launcherShortcut") {
                options.get_validated("launcherShortcut", LauncherShortcut::Disabled, |value| {
                    _validate_shortcut(value.binding())
                })
            } else {
                LauncherShortcut::Unconfigured
            },
            theme: options.get("theme", ThemePreference::System),
            language: options.get("language", nanika_localization::LanguagePreference::System),
            hide_on_blur: options.get("hideOnBlur", true)
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != crate::CONFIG_FORMAT_VERSION {
            return Err("Invalid launcher preferences.".to_owned());
        }
        _validate_shortcut(self.launcher_shortcut.binding())
    }

    pub fn save(&self, store: &ConfigStore) -> Result<(), String> {
        self.validate()?;
        if !store
            .load::<Self>(store.config_file())
            .is_ok_and(|stored| stored.validate().is_ok())
        {
            return store
                .save(store.config_file(), self)
                .map_err(|error| error.to_string());
        }
        let serde_json::Value::Object(fields) =
            serde_json::to_value(self).map_err(|error| error.to_string())?
        else {
            return Err("Launcher preferences must serialize to a JSON object.".to_owned());
        };
        store
            .update::<Self>(store.config_file(), fields, Self::validate)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

fn _validate_shortcut(value: Option<&str>) -> Result<(), String> {
    if value.is_some_and(|value| {
        value.is_empty() || value.len() > 128 || value.chars().any(char::is_control)
    }) {
        return Err("Invalid launcher shortcut.".into());
    }
    Ok(())
}
