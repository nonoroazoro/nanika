use std::fs;
use std::path::{Path, PathBuf};

use jsonc_parser::{
    ParseOptions,
    cst::{CstInputValue, CstRootNode}
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    _ensure_supported_format, _ensure_supported_value, ConfigError, ConfigOptions, backup_path,
    load_jsonc, relative_config_path, save_atomic, save_jsonc
};

/// Configuration stored inside the application data directory.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    config_root: PathBuf,
    machine_root: PathBuf
}

impl ConfigStore {
    /// Open the fixed configuration directory under the application data root.
    pub fn open(machine_root: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let machine_root = machine_root.as_ref();
        if !is_normalized_absolute(machine_root) {
            return Err(ConfigError::Invalid(
                "machine root must be a normalized absolute path".to_owned()
            ));
        }
        let config_root = machine_root.join("config");
        fs::create_dir_all(&config_root)?;
        Ok(Self {
            config_root,
            machine_root: machine_root.to_path_buf()
        })
    }

    pub fn config_root(&self) -> &Path {
        &self.config_root
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_root.join("nanika.jsonc")
    }

    pub fn extensions_file(&self) -> PathBuf {
        self.config_root.join("extensions.jsonc")
    }

    pub fn extension_configuration_file(&self, extension_id: &str) -> Result<PathBuf, ConfigError> {
        if !nanika_foundation::is_valid_extension_id(extension_id) {
            return Err(ConfigError::Invalid(format!(
                "invalid extension id: {extension_id}"
            )));
        }
        Ok(self
            .config_root
            .join("extensions")
            .join(extension_id)
            .join("settings.jsonc"))
    }

    /// Parse a JSONC file into a typed Rust boundary.
    pub fn load<T: DeserializeOwned>(&self, path: impl AsRef<Path>) -> Result<T, ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;
        load_jsonc(path)
    }

    pub fn options(&self, path: impl AsRef<Path>) -> Result<ConfigOptions, ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;
        Ok(ConfigOptions::load(path))
    }

    /// Serialize a typed value and replace a config file with a synced temporary file.
    pub fn save<T: Serialize>(&self, path: impl AsRef<Path>, value: &T) -> Result<(), ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;
        _ensure_supported_format(path)?;
        let backup = backup_path(&self.machine_root, &self.config_root, path)?;
        save_jsonc(path, value, Some(&backup))
    }

    /// Update top-level properties while preserving unrelated JSONC comments and formatting.
    pub fn update<T: DeserializeOwned>(
        &self,
        path: impl AsRef<Path>,
        updates: impl IntoIterator<Item = (String, Value)>,
        validate: impl FnOnce(&T) -> Result<(), String>
    ) -> Result<T, ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;

        let existing = match fs::read(path) {
            Ok(bytes) => {
                String::from_utf8(bytes).map_err(|error| ConfigError::Parse(error.to_string()))?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}\n".to_owned(),
            Err(error) => return Err(error.into())
        };
        let existing_value: Value =
            jsonc_parser::parse_to_serde_value(&existing, &ParseOptions::default())
                .map_err(|error| ConfigError::Parse(error.to_string()))?;
        _ensure_supported_value(&existing_value, path)?;
        let root = CstRootNode::parse(&existing, &ParseOptions::default())
            .map_err(|error| ConfigError::Parse(error.to_string()))?;
        let object = root.object_value_or_set();
        for (key, value) in updates {
            let value = cst_value(value)?;
            if let Some(property) = object.get(&key) {
                property.set_value(value);
            } else {
                object.append(&key, value);
            }
        }
        let mut text = root.to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let typed = jsonc_parser::parse_to_serde_value(&text, &ParseOptions::default())
            .map_err(|error| ConfigError::Parse(error.to_string()))?;
        validate(&typed).map_err(ConfigError::Invalid)?;
        let backup = backup_path(&self.machine_root, &self.config_root, path)?;
        save_atomic(path, text.as_bytes(), Some(&backup))?;
        Ok(typed)
    }

    /// Replace selected members of one object while preserving unrelated CST nodes.
    pub fn update_object<T: DeserializeOwned>(
        &self,
        path: impl AsRef<Path>,
        object_name: &str,
        updates: impl IntoIterator<Item = (String, Option<Value>)>,
        validate: impl FnOnce(&T) -> Result<(), String>
    ) -> Result<T, ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;

        let existing = String::from_utf8(fs::read(path)?)
            .map_err(|error| ConfigError::Parse(error.to_string()))?;
        let existing_value: Value =
            jsonc_parser::parse_to_serde_value(&existing, &ParseOptions::default())
                .map_err(|error| ConfigError::Parse(error.to_string()))?;
        _ensure_supported_value(&existing_value, path)?;
        if let Some(member) = existing_value.get(object_name)
            && !member.is_object()
        {
            return Err(ConfigError::Invalid(format!(
                "configuration member {object_name} must be a JSON object at {}; existing file was preserved",
                path.display()
            )));
        }
        let root = CstRootNode::parse(&existing, &ParseOptions::default())
            .map_err(|error| ConfigError::Parse(error.to_string()))?;
        let object = root.object_value_or_set().object_value_or_set(object_name);
        for (key, value) in updates {
            match (object.get(&key), value) {
                (Some(property), Some(value)) => property.set_value(cst_value(value)?),
                (None, Some(value)) => {
                    object.append(&key, cst_value(value)?);
                }
                (Some(property), None) => property.remove(),
                (None, None) => {}
            }
        }
        let mut text = root.to_string();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let typed = jsonc_parser::parse_to_serde_value(&text, &ParseOptions::default())
            .map_err(|error| ConfigError::Parse(error.to_string()))?;
        validate(&typed).map_err(ConfigError::Invalid)?;
        let backup = backup_path(&self.machine_root, &self.config_root, path)?;
        save_atomic(path, text.as_bytes(), Some(&backup))?;
        Ok(typed)
    }
}

fn cst_value(value: Value) -> Result<CstInputValue, ConfigError> {
    match value {
        Value::Null => Ok(CstInputValue::Null),
        Value::Bool(value) => Ok(CstInputValue::Bool(value)),
        Value::Number(value) => Ok(CstInputValue::Number(value.to_string())),
        Value::String(value) => Ok(CstInputValue::String(value)),
        Value::Array(values) => values
            .into_iter()
            .map(cst_value)
            .collect::<Result<Vec<_>, _>>()
            .map(CstInputValue::Array),
        Value::Object(values) => values
            .into_iter()
            .map(|(key, value)| Ok((key, cst_value(value)?)))
            .collect::<Result<Vec<_>, ConfigError>>()
            .map(CstInputValue::Object)
    }
}

fn is_normalized_absolute(path: &Path) -> bool {
    path.is_absolute()
        && path.components().all(|component| {
            matches!(
                component,
                std::path::Component::Prefix(_)
                    | std::path::Component::RootDir
                    | std::path::Component::Normal(_)
            )
        })
}
