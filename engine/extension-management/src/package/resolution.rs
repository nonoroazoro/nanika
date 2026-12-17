use std::fs;
use std::path::Path;

use nanika_config::{ConfigStore, ExtensionRegistryTransaction};
use nanika_storage::{ExtensionKind, NanikaPaths, StoredExtension};

use crate::ExtensionPackageError;
use crate::package::manifest_validation::{
    load_extension_manifest, reject_external_builtin_identity, target_entrypoint
};

/// Resolve installed external processes without allowing one broken package to block startup.
pub fn resolve_installed_extensions(
    paths: &NanikaPaths,
    installed: &[StoredExtension],
    built_in_ids: &[String]
) -> (
    Vec<crate::InstalledExtension>,
    Vec<crate::ExtensionResolutionError>
) {
    let mut resolved = Vec::new();
    let mut errors = Vec::new();
    if let Err(error) = reject_incomplete_package_transaction(paths) {
        errors.push(crate::ExtensionResolutionError::new(
            "package-transaction",
            error.to_string()
        ));
        return (resolved, errors);
    }
    for extension in installed
        .iter()
        .filter(|extension| extension.kind == ExtensionKind::External)
    {
        match resolve_installed_extension(paths, extension, built_in_ids) {
            Ok(extension) => resolved.push(extension),
            Err(error) => errors.push(crate::ExtensionResolutionError::new(
                &extension.extension_id,
                error.to_string()
            ))
        }
    }
    (resolved, errors)
}

pub(crate) fn reject_incomplete_package_transaction(
    paths: &NanikaPaths
) -> Result<(), ExtensionPackageError> {
    let extensions_root = paths.packages_dir();
    let Some(transaction) = crate::PackageTransaction::load(&extensions_root)? else {
        return Ok(());
    };
    transaction.validate()?;
    Err(ExtensionPackageError::Manifest(format!(
        "incomplete extension package transaction detected: operation={}, extension={}; no files were changed; an explicit repair operation is required",
        transaction.operation, transaction.extension_id
    )))
}

pub(crate) fn validate_managed_path(root: &Path, path: &Path) -> Result<(), ExtensionPackageError> {
    if path == root || !path.starts_with(root) {
        return Err(ExtensionPackageError::Manifest(
            "extension path escaped its managed root".to_owned()
        ));
    }
    Ok(())
}

/// Ensure the registry lock is held before reading or mutating any extension lifecycle state.
pub(crate) fn acquire_registry_lock(
    store: &ConfigStore
) -> Result<ExtensionRegistryTransaction, ExtensionPackageError> {
    ExtensionRegistryTransaction::begin(store).map_err(ExtensionPackageError::Config)
}

fn resolve_installed_extension(
    paths: &NanikaPaths,
    installed: &StoredExtension,
    built_in_ids: &[String]
) -> Result<crate::InstalledExtension, ExtensionPackageError> {
    let relative_install = installed.install_path.as_deref().ok_or_else(|| {
        ExtensionPackageError::Manifest("active install path is missing".to_owned())
    })?;
    if relative_install.as_os_str().is_empty()
        || !relative_install
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
    {
        return Err(ExtensionPackageError::Manifest(
            "extension path escaped its managed root".to_owned()
        ));
    }
    let extensions_root = paths.packages_dir();
    let install_path = extensions_root.join(relative_install);
    validate_managed_path(&extensions_root, &install_path)?;
    let canonical_root = fs::canonicalize(&extensions_root)?;
    let canonical_install = fs::canonicalize(install_path)?;
    validate_managed_path(&canonical_root, &canonical_install)?;
    let manifest = load_extension_manifest(canonical_install.join("manifest.jsonc"))?;
    reject_external_builtin_identity(&manifest, built_in_ids)?;
    if manifest.id != installed.extension_id
        || installed.version.as_deref() != Some(manifest.version.as_str())
    {
        return Err(ExtensionPackageError::Manifest(
            "installed manifest identity does not match host state".to_owned()
        ));
    }
    let entrypoint = target_entrypoint(&manifest, nanika_platform::target_triple())?;
    let program = canonical_install.join(entrypoint);
    validate_managed_path(&canonical_install, &program)?;
    if !program.is_file() {
        return Err(ExtensionPackageError::Manifest(
            "active target entrypoint is missing".to_owned()
        ));
    }
    let program = fs::canonicalize(program)?;
    validate_managed_path(&canonical_install, &program)?;
    crate::InstalledExtension::from_manifest(manifest, program, canonical_install, false)
}
