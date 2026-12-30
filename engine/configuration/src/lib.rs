//! Human-edited JSONC configuration boundary.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use nanika_platform::atomic_replace;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

use jsonc_parser::{ParseOptions, errors::ParseError, parse_to_serde_value};
use serde::{Serialize, de::DeserializeOwned};

#[path = "CommandPreference.rs"]
mod command_preference;
#[path = "ConfigError.rs"]
mod config_error;
#[path = "ConfigOptions.rs"]
mod config_options;
#[path = "ConfigStatus.rs"]
mod config_status;
#[path = "ConfigStore.rs"]
mod config_store;
#[path = "ExtensionConfigurationFile.rs"]
mod extension_configuration_file;
#[path = "ExtensionRegistryConfig.rs"]
mod extension_registry_config;

pub use command_preference::*;
pub use config_error::*;
pub use config_options::*;
pub use config_status::*;
pub use config_store::*;
pub use extension_configuration_file::*;
pub use extension_registry_config::*;
#[path = "LauncherPreferences.rs"]
mod launcher_preferences;
pub use launcher_preferences::*;
#[path = "LauncherShortcut.rs"]
mod launcher_shortcut;
pub use launcher_shortcut::*;

pub const CONFIG_FORMAT_VERSION: u32 = 1;

pub(crate) fn load_jsonc<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<T, ConfigError> {
    let text = String::from_utf8(fs::read(path)?)
        .map_err(|error| ConfigError::Parse(error.to_string()))?;
    parse_to_serde_value(&text, &ParseOptions::default()).map_err(parse_error)
}

pub(crate) fn save_jsonc<T: Serialize>(
    path: impl AsRef<Path>,
    value: &T,
    backup: Option<&Path>
) -> Result<(), ConfigError> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    save_atomic(path, text.as_bytes(), backup)
}

pub(crate) fn save_atomic(
    path: impl AsRef<Path>,
    bytes: &[u8],
    backup: Option<&Path>
) -> Result<(), ConfigError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        _ensure_private_dir(parent)?;
    }
    let temporary = path.with_extension(format!(
        "tmp-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| ConfigError::Invalid(error.to_string()))?
            .as_nanos(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = _open_private_temp(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        _restrict_file_permissions(&temporary)?;
        if let Some(backup) = backup
            && path.is_file()
        {
            copy_atomic(path, backup)?;
        }
        atomic_replace(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn backup_path(
    backup_root: &Path,
    config_root: &Path,
    path: &Path
) -> Result<PathBuf, ConfigError> {
    let relative = relative_config_path(config_root, path)?;
    Ok(backup_root.join(relative))
}

fn relative_config_path<'a>(root: &Path, path: &'a Path) -> Result<&'a Path, ConfigError> {
    let relative = path.strip_prefix(root).map_err(|_| {
        ConfigError::Invalid("configuration path is outside the config root".to_owned())
    })?;
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(ConfigError::Invalid(
            "configuration path is not a normalized file path".to_owned()
        ));
    }
    Ok(relative)
}

fn copy_atomic(source: &Path, target: &Path) -> Result<(), ConfigError> {
    if let Some(parent) = target.parent() {
        _ensure_private_dir(parent)?;
    }
    let temporary = target.with_extension(format!(
        "backup-tmp-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| ConfigError::Invalid(error.to_string()))?
            .as_nanos(),
        TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut input = File::open(source)?;
        let mut output = _open_private_temp(&temporary)?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
        drop(output);
        _restrict_file_permissions(&temporary)?;
        atomic_replace(&temporary, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn parse_error(error: ParseError) -> ConfigError {
    ConfigError::Parse(error.to_string())
}

#[path = "ExtensionRegistryTransaction.rs"]
mod extension_registry_transaction;
pub use extension_registry_transaction::*;

/// Unknown versions and syntax errors must never enter managed overwrite paths.
/// Known historical versions must be migrated before this admission check.
pub(crate) fn _ensure_supported_value(
    value: &serde_json::Value,
    path: &Path
) -> Result<(), ConfigError> {
    if !value.is_object() {
        return Err(ConfigError::Invalid(format!(
            "configuration root must be a JSON object at {}; existing file was preserved",
            path.display()
        )));
    }
    if let Some(version) = value.get("formatVersion") {
        match version.as_u64() {
            Some(version) if version == u64::from(CONFIG_FORMAT_VERSION) => {}
            Some(version) => {
                return Err(ConfigError::Invalid(format!(
                    "unsupported configuration format {version} at {}; existing file was preserved",
                    path.display()
                )));
            }
            None => {
                return Err(ConfigError::Invalid(format!(
                    "unsupported configuration format at {}; existing file was preserved",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

pub(crate) fn _ensure_supported_format(path: &Path) -> Result<(), ConfigError> {
    match load_jsonc::<serde_json::Value>(path) {
        Ok(value) => _ensure_supported_value(&value, path),
        Err(ConfigError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error)
    }
}

pub(crate) fn _ensure_private_dir(path: &Path) -> Result<(), ConfigError> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn _open_private_temp(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(unix)]
fn _restrict_file_permissions(path: &Path) -> Result<(), ConfigError> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn _restrict_file_permissions(_path: &Path) -> Result<(), ConfigError> {
    Ok(())
}
