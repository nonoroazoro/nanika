use std::fs::{self, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ExtensionPackageError;

const TRANSACTION_FILE: &str = ".package-transaction.json";
const FORMAT_VERSION: u32 = 1;

/// Durable evidence that one destructive package artifact mutation was interrupted.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PackageTransaction {
    pub(crate) format_version: u32,
    pub(crate) operation: String,
    pub(crate) extension_id: String,
    pub(crate) version: Option<String>,
    pub(crate) backup_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) previous_enabled: Option<bool>
}

impl PackageTransaction {
    pub(crate) fn replacement(extension_id: &str, version: &str, backup_name: &str) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            operation: "replace".to_owned(),
            extension_id: extension_id.to_owned(),
            version: Some(version.to_owned()),
            backup_name: backup_name.to_owned(),
            previous_enabled: None
        }
    }

    pub(crate) fn removal(extension_id: &str, backup_name: &str, previous_enabled: bool) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            operation: "remove".to_owned(),
            extension_id: extension_id.to_owned(),
            version: None,
            backup_name: backup_name.to_owned(),
            previous_enabled: Some(previous_enabled)
        }
    }

    pub(crate) fn load(root: &Path) -> Result<Option<Self>, ExtensionPackageError> {
        let path = root.join(TRANSACTION_FILE);
        let file = match nanika_platform::open_regular_file(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into())
        };
        let mut bytes = Vec::new();
        file.take(64 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 64 * 1024 {
            return Err(ExtensionPackageError::Manifest(
                "package transaction journal exceeds size limit".to_owned()
            ));
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| {
            ExtensionPackageError::Manifest(format!(
                "package transaction journal is invalid: {error}"
            ))
        })?;
        if let Some(version) = value.as_object().and_then(|obj| obj.get("formatVersion"))
            && let Some(version) = version.as_u64()
            && version != u64::from(FORMAT_VERSION)
        {
            return Err(ExtensionPackageError::Manifest(format!(
                "unsupported package transaction format version {version}"
            )));
        }
        serde_json::from_value(value).map(Some).map_err(|error| {
            ExtensionPackageError::Manifest(format!(
                "package transaction journal is invalid: {error}"
            ))
        })
    }

    pub(crate) fn save(&self, root: &Path) -> Result<(), ExtensionPackageError> {
        let path = root.join(TRANSACTION_FILE);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(ExtensionPackageError::Manifest(
                    "an incomplete package transaction requires explicit repair".to_owned()
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into())
        }
        let temporary = root.join(format!(".package-transaction-{}.partial", Uuid::new_v4()));
        let result = (|| {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temporary)?;
            let bytes = serde_json::to_vec(self).map_err(|error| {
                ExtensionPackageError::Manifest(format!(
                    "package transaction journal could not be encoded: {error}"
                ))
            })?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    pub(crate) fn clear(root: &Path) -> Result<(), ExtensionPackageError> {
        match fs::remove_file(root.join(TRANSACTION_FILE)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into())
        }
    }

    pub(crate) fn validate(&self) -> Result<(), ExtensionPackageError> {
        if self.format_version != FORMAT_VERSION {
            return Err(ExtensionPackageError::Manifest(format!(
                "unsupported package transaction format version {}",
                self.format_version
            )));
        }
        if !nanika_storage::is_valid_extension_id(&self.extension_id) {
            return Err(ExtensionPackageError::Manifest(
                "package transaction journal has an invalid extension id".to_owned()
            ));
        }
        let mut backup_components = Path::new(&self.backup_name).components();
        if !matches!(backup_components.next(), Some(Component::Normal(_)))
            || backup_components.next().is_some()
        {
            return Err(ExtensionPackageError::Manifest(
                "package transaction journal has an invalid backup name".to_owned()
            ));
        }
        match self.operation.as_str() {
            "replace" => {
                let version = self.version.as_deref().ok_or_else(|| {
                    ExtensionPackageError::Manifest(
                        "replacement transaction journal has no version".to_owned()
                    )
                })?;
                semver::Version::parse(version)
                    .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
                let expected_prefix = format!(".replaced-{version}-");
                if self
                    .backup_name
                    .strip_prefix(&expected_prefix)
                    .is_none_or(str::is_empty)
                {
                    return Err(ExtensionPackageError::Manifest(
                        "replacement transaction journal has an invalid backup name".to_owned()
                    ));
                }
            }
            "remove" if self.version.is_none() => {
                let expected_prefix = format!(".removed-{}-", self.extension_id);
                if self
                    .backup_name
                    .strip_prefix(&expected_prefix)
                    .is_none_or(str::is_empty)
                {
                    return Err(ExtensionPackageError::Manifest(
                        "removal transaction journal has an invalid backup name".to_owned()
                    ));
                }
            }
            "remove" => {
                return Err(ExtensionPackageError::Manifest(
                    "removal transaction journal unexpectedly has a version".to_owned()
                ));
            }
            _ => {
                return Err(ExtensionPackageError::Manifest(
                    "package transaction journal has an invalid operation".to_owned()
                ));
            }
        }
        Ok(())
    }
}
