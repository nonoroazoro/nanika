use std::fs;
use std::path::{Component, Path, PathBuf};

use jsonc_parser::{
    ParseOptions,
    cst::{CstInputValue, CstRootNode}
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    _ensure_supported_format, _ensure_supported_value, CONFIG_FORMAT_VERSION, ConfigError,
    ConfigOptions, ConfigStatus, backup_path, load_jsonc, relative_config_path, save_atomic,
    save_jsonc
};

/// Configuration stored under the resolved user configuration root with backups in cache.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    config_root: PathBuf,
    backup_root: PathBuf
}

impl ConfigStore {
    /// Validate `config_root` and `backup_root` without mutating the filesystem until a write occurs.
    pub fn open(
        config_root: impl AsRef<Path>,
        backup_root: impl AsRef<Path>
    ) -> Result<Self, ConfigError> {
        let config_root = config_root.as_ref();
        let backup_root = backup_root.as_ref();
        if !_is_normalized_non_root_absolute(config_root)
            || !_is_normalized_non_root_absolute(backup_root)
        {
            return Err(ConfigError::Invalid(
                "configuration and backup roots must be non-root normalized absolute paths"
                    .to_owned()
            ));
        }
        if config_root.starts_with(backup_root) || backup_root.starts_with(config_root) {
            return Err(ConfigError::Invalid(
                "configuration and backup roots must not overlap".to_owned()
            ));
        }
        _validate_existing_dir_read_only(config_root)?;
        _validate_existing_dir_read_only(backup_root)?;
        Ok(Self {
            config_root: config_root.to_path_buf(),
            backup_root: backup_root.to_path_buf()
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
            .join(format!("{extension_id}.jsonc")))
    }

    /// Inspect a JSONC configuration file read-only without modifying or creating files.
    pub fn inspect(&self, path: impl AsRef<Path>) -> Result<ConfigStatus, ConfigError> {
        let path = path.as_ref();
        relative_config_path(&self.config_root, path)?;
        match load_jsonc::<Value>(path) {
            Ok(Value::Object(map)) => {
                let Some(version) = map
                    .get("formatVersion")
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok())
                    .filter(|version| *version >= 1)
                else {
                    return Ok(ConfigStatus::Invalid);
                };
                if version == CONFIG_FORMAT_VERSION {
                    Ok(ConfigStatus::Current { version })
                } else if version < CONFIG_FORMAT_VERSION {
                    Ok(ConfigStatus::UpgradeRequired {
                        current_version: version,
                        target_version: CONFIG_FORMAT_VERSION
                    })
                } else {
                    Ok(ConfigStatus::UnsupportedNewer {
                        current_version: version,
                        target_version: CONFIG_FORMAT_VERSION
                    })
                }
            }
            Ok(_) | Err(ConfigError::Parse(_)) => Ok(ConfigStatus::Invalid),
            Err(ConfigError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(ConfigStatus::Absent)
            }
            Err(error) => Err(error)
        }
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
        let backup = backup_path(&self.backup_root, &self.config_root, path)?;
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
        let backup = backup_path(&self.backup_root, &self.config_root, path)?;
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
        let backup = backup_path(&self.backup_root, &self.config_root, path)?;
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

fn _is_normalized_non_root_absolute(path: &Path) -> bool {
    if _has_unnormalized_dot_segment(path) {
        return false;
    }
    path.is_absolute()
        && path.parent().is_some()
        && path.components().all(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::Normal(_)
            )
        })
}

#[cfg(unix)]
fn _has_unnormalized_dot_segment(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str()
        .as_bytes()
        .split(|&byte| byte == b'/')
        .any(|segment| segment == b"." || segment == b"..")
}

#[cfg(windows)]
fn _has_unnormalized_dot_segment(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    const DOT: u16 = b'.' as u16;
    const SLASH: u16 = b'/' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.split(|&unit| unit == SLASH || unit == BACKSLASH)
        .any(|segment| segment == [DOT] || segment == [DOT, DOT])
}

fn _validate_existing_dir_read_only(dir: &Path) -> Result<(), ConfigError> {
    for ancestor in dir.ancestors().skip(1) {
        if let Ok(meta) = fs::metadata(ancestor)
            && !meta.is_dir()
        {
            return Err(ConfigError::Io(std::io::Error::new(
                std::io::ErrorKind::NotADirectory,
                format!(
                    "configuration ancestor is not a directory: {}",
                    ancestor.display()
                )
            )));
        }
    }
    match fs::metadata(dir) {
        Ok(meta) if !meta.is_dir() => Err(ConfigError::Io(std::io::Error::new(
            std::io::ErrorKind::NotADirectory,
            format!(
                "configuration directory is a regular file: {}",
                dir.display()
            )
        ))),
        Ok(_) => {
            fs::read_dir(dir)?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ConfigError::Io(error))
    }
}
