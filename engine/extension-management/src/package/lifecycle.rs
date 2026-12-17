use std::fs;
use std::path::{Path, PathBuf};

use nanika_config::{ConfigStore, ExtensionRegistryTransaction};
use nanika_storage::{ExtensionKind, HostDatabase, NanikaPaths, StoredExtension};
use semver::Version;
use uuid::Uuid;

use crate::package::archive::{MAX_PACKAGE_BYTES, extract_package, validate_package_path};
use crate::package::manifest_validation::{
    load_extension_manifest, reject_external_builtin_identity, target_entrypoint
};
use crate::package::resolution::{
    acquire_registry_lock, reject_incomplete_package_transaction, validate_managed_path
};
use crate::{
    ExtensionPackageError, InstalledExtension, PackageOperation, PackageRepairOutcome,
    PackageTransaction, StagedPackage, StagingDirectory
};

/// Validate, stage, and activate one local `.nanika` package.
pub fn install_package(
    package_path: &Path,
    paths: &NanikaPaths,
    store: &ConfigStore,
    built_in_ids: &[String]
) -> Result<InstalledExtension, ExtensionPackageError> {
    _apply_package(
        package_path,
        paths,
        store,
        built_in_ids,
        PackageOperation::Install
    )
}

/// Validate and activate a newer local `.nanika` package for an installed extension.
pub fn update_package(
    package_path: &Path,
    paths: &NanikaPaths,
    store: &ConfigStore,
    built_in_ids: &[String]
) -> Result<InstalledExtension, ExtensionPackageError> {
    _apply_package(
        package_path,
        paths,
        store,
        built_in_ids,
        PackageOperation::Update
    )
}

/// Persist enablement for any installed extension. The registry is the sole authority.
/// Callers own host lifetime coordination; this operation does not stop a live process.
pub fn set_extension_enabled(
    extension_id: &str,
    enabled: bool,
    paths: &NanikaPaths,
    store: &ConfigStore
) -> Result<(), ExtensionPackageError> {
    if !nanika_storage::is_valid_extension_id(extension_id) {
        return Err(ExtensionPackageError::Manifest(
            "invalid extension id".to_owned()
        ));
    }
    let mut registry = acquire_registry_lock(store)?;
    reject_incomplete_package_transaction(paths)?;
    let database = HostDatabase::open(paths.host_database())?;
    database
        .extension(extension_id)?
        .ok_or_else(|| ExtensionPackageError::Manifest("extension is not installed".to_owned()))?;
    registry.set_enabled(extension_id, enabled);
    registry.save().map_err(ExtensionPackageError::Config)
}

/// Remove external executable versions while preserving extension configuration and data.
pub fn remove_extension(
    extension_id: &str,
    paths: &NanikaPaths,
    store: &ConfigStore
) -> Result<(), ExtensionPackageError> {
    if !nanika_storage::is_valid_extension_id(extension_id) {
        return Err(ExtensionPackageError::Manifest(
            "invalid extension id".to_owned()
        ));
    }
    let mut registry = acquire_registry_lock(store)?;
    reject_incomplete_package_transaction(paths)?;
    let database = HostDatabase::open(paths.host_database())?;
    let installed = database
        .extension(extension_id)?
        .ok_or_else(|| ExtensionPackageError::Manifest("extension is not installed".to_owned()))?;
    if installed.kind != ExtensionKind::External {
        return Err(ExtensionPackageError::Manifest(
            "built-in extensions cannot be removed".to_owned()
        ));
    }
    let extensions_root = paths.packages_dir();
    let extension_root = extensions_root.join(extension_id);
    validate_managed_path(&extensions_root, &extension_root)?;
    let removed_root =
        extensions_root.join(format!(".removed-{}-{}", extension_id, Uuid::new_v4()));
    let previous_enabled = registry.is_enabled(extension_id);
    let mut guard = PackageMutationGuard::new(&extensions_root);
    if _path_exists_no_follow(&extension_root)? {
        let canonical_extensions_root = fs::canonicalize(&extensions_root)?;
        _validate_managed_directory(&canonical_extensions_root, &extension_root)?;
        let backup_name = _backup_name(&removed_root, "removal")?;
        let transaction = PackageTransaction::removal(extension_id, backup_name, previous_enabled);
        guard.stage_backup(&extension_root, &removed_root, transaction)?;
    }

    registry.remove(extension_id);
    if let Err(error) = registry.save() {
        if let Err(rollback) = guard.rollback_directory(&extension_root, &removed_root) {
            return Err(ExtensionPackageError::Config(format!(
                "extension removal configuration failed: {error}; {rollback}"
            )));
        }
        return Err(ExtensionPackageError::Config(error));
    }
    let database_result = database.remove_external_extension(extension_id);
    if !matches!(database_result, Ok(true)) {
        let operation_error = match database_result {
            Ok(false) => ExtensionPackageError::Manifest("extension is not removable".to_owned()),
            Err(error) => error.into(),
            Ok(true) => unreachable!("successful removal returns before rollback")
        };
        return Err(_rollback_registry_and_artifact(
            operation_error,
            &registry,
            &mut guard,
            &extension_root,
            &removed_root
        ));
    }

    let backup = _path_exists_no_follow(&removed_root)?.then_some(removed_root.as_path());
    guard.commit_and_cleanup(&extensions_root, backup)?;
    Ok(())
}

/// Explicitly recover an interrupted package transaction journal without silent startup healing.
pub fn repair_package_transaction(
    paths: &NanikaPaths,
    store: &ConfigStore
) -> Result<PackageRepairOutcome, ExtensionPackageError> {
    let mut registry = acquire_registry_lock(store)?;
    let extensions_root = paths.packages_dir();
    fs::create_dir_all(&extensions_root)?;
    let Some(transaction) = PackageTransaction::load(&extensions_root)? else {
        return Ok(PackageRepairOutcome::NothingToRepair);
    };
    transaction.validate()?;
    let database = HostDatabase::open(paths.host_database())?;
    let installed = database.extension(&transaction.extension_id)?;

    match transaction.operation.as_str() {
        "replace" => _repair_replacement(
            &extensions_root,
            &transaction,
            installed.as_ref(),
            &mut registry
        ),
        "remove" => _repair_removal(
            &extensions_root,
            &transaction,
            installed.as_ref(),
            &mut registry
        ),
        _ => unreachable!("validated package transaction operation")
    }
}

fn _apply_package(
    package_path: &Path,
    paths: &NanikaPaths,
    store: &ConfigStore,
    built_in_ids: &[String],
    operation: PackageOperation
) -> Result<InstalledExtension, ExtensionPackageError> {
    validate_package_path(package_path)?;
    let extension_root = paths.packages_dir();
    fs::create_dir_all(&extension_root)?;
    let staged_package = StagedPackage::create(
        package_path,
        extension_root.join(format!(".package-{}.partial", Uuid::new_v4())),
        MAX_PACKAGE_BYTES
    )?;
    let digest = staged_package.digest().to_owned();
    let stage_path = extension_root.join(format!(".staging-{}", Uuid::new_v4()));
    let mut stage = StagingDirectory::create(stage_path)?;
    extract_package(staged_package.path(), stage.path())?;

    let manifest = load_extension_manifest(stage.path().join("manifest.jsonc"))?;
    reject_external_builtin_identity(&manifest, built_in_ids)?;
    let target = nanika_platform::target_triple();
    let entrypoint = target_entrypoint(&manifest, target)?;
    let staged_program = stage.path().join(&entrypoint);
    if !staged_program.is_file() {
        return Err(ExtensionPackageError::Manifest(format!(
            "target entrypoint is missing: {}",
            entrypoint.display()
        )));
    }
    let mut installed = InstalledExtension::from_manifest(
        manifest.clone(),
        staged_program.clone(),
        stage.path().to_path_buf(),
        false
    )?;
    nanika_platform::make_executable(&staged_program)?;
    fs::write(stage.path().join(".package.sha256"), format!("{digest}\n"))?;

    // Acquire the registry lock before inspecting transaction state or database records.
    let mut registry = acquire_registry_lock(store)?;
    reject_incomplete_package_transaction(paths)?;
    let database = HostDatabase::open(paths.host_database())?;
    let previous = database.extension(&manifest.id)?;
    if previous
        .as_ref()
        .is_some_and(|extension| extension.kind == ExtensionKind::BuiltIn)
    {
        return Err(ExtensionPackageError::Manifest(
            "an external package cannot replace a built-in extension".to_owned()
        ));
    }
    _validate_package_operation(operation, &manifest.version, previous.as_ref())?;
    let enabled = registry.is_enabled(&manifest.id);

    let extension_id_root = _prepare_extension_root(&extension_root, &manifest.id)?;
    let version_root = extension_id_root.join(&manifest.version);
    let mut guard = PackageMutationGuard::new(&extension_root);
    let replaced_root = if _path_exists_no_follow(&version_root)? {
        _validate_version_directory(&extension_root, &version_root)?;
        let existing_digest = fs::read_to_string(version_root.join(".package.sha256"))?;
        if existing_digest.trim() != digest {
            return Err(ExtensionPackageError::Manifest(format!(
                "extension version {} is immutable and has a different digest",
                manifest.version
            )));
        }
        let replaced =
            extension_id_root.join(format!(".replaced-{}-{}", manifest.version, Uuid::new_v4()));
        let backup_name = _backup_name(&replaced, "replacement")?;
        let transaction =
            PackageTransaction::replacement(&manifest.id, &manifest.version, backup_name);
        guard.stage_backup(&version_root, &replaced, transaction)?;
        Some(replaced)
    } else {
        None
    };
    if let Err(error) = fs::rename(stage.path(), &version_root) {
        if let Some(replaced) = &replaced_root
            && let Err(rollback) = guard.rollback_directory(&version_root, replaced)
        {
            return Err(ExtensionPackageError::Config(format!(
                "package activation failed: {error}; {rollback}"
            )));
        }
        return Err(error.into());
    }
    stage.commit();

    registry.set_enabled(&manifest.id, enabled);
    if let Err(error) = registry.save() {
        if let Err(rollback) =
            _rollback_version(&extension_root, &version_root, replaced_root.as_deref())
        {
            return Err(ExtensionPackageError::Config(format!(
                "package configuration save failed: {error}; artifact rollback failed: {rollback}"
            )));
        }
        if let Err(clear_error) = guard.clear_journal() {
            return Err(ExtensionPackageError::Config(format!(
                "package configuration save failed: {error}; journal cleanup failed: {clear_error}"
            )));
        }
        return Err(ExtensionPackageError::Config(error));
    }
    let relative_install_path = std::path::PathBuf::from(&manifest.id).join(&manifest.version);
    if let Err(error) = database.install_external_extension(
        &manifest.id,
        &manifest.version,
        &relative_install_path,
        &digest
    ) {
        let mut errors = vec![format!("extension storage failed: {error}")];
        if let Err(rollback) = registry.rollback() {
            errors.push(format!("configuration rollback failed: {rollback}"));
        }
        if let Err(rollback) =
            _rollback_version(&extension_root, &version_root, replaced_root.as_deref())
        {
            errors.push(format!("artifact rollback failed: {rollback}"));
        } else if let Err(clear_error) = guard.clear_journal() {
            errors.push(format!("journal cleanup failed: {clear_error}"));
        }
        if errors.len() == 1 {
            return Err(error.into());
        }
        return Err(ExtensionPackageError::Config(errors.join("; ")));
    }

    guard.commit_and_cleanup(&extension_id_root, replaced_root.as_deref())?;
    installed.program = version_root.join(entrypoint);
    installed.resource_root = version_root;
    Ok(installed)
}

fn _repair_replacement(
    extensions_root: &Path,
    transaction: &PackageTransaction,
    installed: Option<&StoredExtension>,
    registry: &mut ExtensionRegistryTransaction
) -> Result<PackageRepairOutcome, ExtensionPackageError> {
    let version = transaction.version.as_deref().ok_or_else(|| {
        ExtensionPackageError::Manifest("replacement transaction journal has no version".to_owned())
    })?;
    let canonical_extensions_root = fs::canonicalize(extensions_root)?;
    let extension_id_root = extensions_root.join(&transaction.extension_id);
    validate_managed_path(extensions_root, &extension_id_root)?;
    if !_path_exists_no_follow(&extension_id_root)? {
        return Err(ExtensionPackageError::Manifest(
            "replacement transaction extension directory is missing".to_owned()
        ));
    }
    let canonical_extension_root =
        _validate_managed_directory(&canonical_extensions_root, &extension_id_root)?;
    let version_root = extension_id_root.join(version);
    let backup_root = extension_id_root.join(&transaction.backup_name);
    validate_managed_path(&extension_id_root, &version_root)?;
    validate_managed_path(&extension_id_root, &backup_root)?;
    let version_exists = _path_exists_no_follow(&version_root)?;
    if version_exists {
        _validate_managed_directory(&canonical_extension_root, &version_root)?;
    }
    let backup_exists = _path_exists_no_follow(&backup_root)?;
    if backup_exists {
        _validate_managed_directory(&canonical_extension_root, &backup_root)?;
    }

    let digest_path = version_root.join(".package.sha256");
    let expected_relative = std::path::PathBuf::from(&transaction.extension_id).join(version);
    let committed = installed.is_some_and(|record| {
        record.kind == ExtensionKind::External
            && record.version.as_deref() == Some(version)
            && record.install_path.as_deref() == Some(expected_relative.as_path())
            && version_exists
            && _is_regular_file_no_follow(&digest_path)
            && fs::read_to_string(&digest_path)
                .ok()
                .zip(record.package_digest.as_deref())
                .is_some_and(|(disk, expected)| disk.trim() == expected)
    });
    if committed {
        PackageTransaction::clear(extensions_root)?;
        if backup_exists {
            _cleanup_backup_dir(&canonical_extension_root, &backup_root);
        }
        return Ok(PackageRepairOutcome::CompletedCommitted);
    }

    if backup_exists {
        if version_exists {
            fs::remove_dir_all(&version_root)?;
        }
        fs::rename(&backup_root, &version_root)?;
    } else if !version_exists {
        return Err(ExtensionPackageError::Manifest(
            "replacement transaction backup and target are both missing".to_owned()
        ));
    }
    if installed.is_none() {
        registry.remove(&transaction.extension_id);
        registry.save().map_err(ExtensionPackageError::Config)?;
    }
    PackageTransaction::clear(extensions_root)?;
    Ok(PackageRepairOutcome::RolledBack)
}

fn _repair_removal(
    extensions_root: &Path,
    transaction: &PackageTransaction,
    installed: Option<&StoredExtension>,
    registry: &mut ExtensionRegistryTransaction
) -> Result<PackageRepairOutcome, ExtensionPackageError> {
    let canonical_extensions_root = fs::canonicalize(extensions_root)?;
    let extension_id_root = extensions_root.join(&transaction.extension_id);
    let backup_root = extensions_root.join(&transaction.backup_name);
    validate_managed_path(extensions_root, &extension_id_root)?;
    validate_managed_path(extensions_root, &backup_root)?;
    let live_exists = _path_exists_no_follow(&extension_id_root)?;
    if live_exists {
        _validate_managed_directory(&canonical_extensions_root, &extension_id_root)?;
    }
    let backup_exists = _path_exists_no_follow(&backup_root)?;
    if backup_exists {
        _validate_managed_directory(&canonical_extensions_root, &backup_root)?;
    }

    if installed.is_none() {
        registry.remove(&transaction.extension_id);
        registry.save().map_err(ExtensionPackageError::Config)?;
        PackageTransaction::clear(extensions_root)?;
        if backup_exists {
            _cleanup_backup_dir(&canonical_extensions_root, &backup_root);
        }
        return Ok(PackageRepairOutcome::CompletedCommitted);
    }

    match (backup_exists, live_exists) {
        (true, false) => fs::rename(&backup_root, &extension_id_root)?,
        (false, true) => {}
        (true, true) | (false, false) => {
            return Err(ExtensionPackageError::Manifest(
                "removal transaction directories are in an inconsistent state".to_owned()
            ));
        }
    }
    if let Some(previous_enabled) = transaction.previous_enabled {
        registry.set_enabled(&transaction.extension_id, previous_enabled);
        registry.save().map_err(ExtensionPackageError::Config)?;
    }
    PackageTransaction::clear(extensions_root)?;
    Ok(PackageRepairOutcome::RolledBack)
}

struct PackageMutationGuard<'a> {
    extensions_root: &'a Path,
    has_journal: bool
}

impl<'a> PackageMutationGuard<'a> {
    fn new(extensions_root: &'a Path) -> Self {
        Self {
            extensions_root,
            has_journal: false
        }
    }

    fn stage_backup(
        &mut self,
        live_path: &Path,
        backup_path: &Path,
        transaction: PackageTransaction
    ) -> Result<(), ExtensionPackageError> {
        transaction.save(self.extensions_root)?;
        if let Err(error) = fs::rename(live_path, backup_path) {
            PackageTransaction::clear(self.extensions_root)?;
            return Err(error.into());
        }
        self.has_journal = true;
        Ok(())
    }

    fn rollback_directory(
        &mut self,
        live_path: &Path,
        backup_path: &Path
    ) -> Result<(), ExtensionPackageError> {
        if _path_exists_no_follow(backup_path)? {
            let canonical_root = fs::canonicalize(self.extensions_root)?;
            _validate_managed_directory(&canonical_root, backup_path)?;
            fs::rename(backup_path, live_path).map_err(|rollback| {
                ExtensionPackageError::Config(format!("artifact rollback failed: {rollback}"))
            })?;
        }
        self.clear_journal()
    }

    fn clear_journal(&mut self) -> Result<(), ExtensionPackageError> {
        if self.has_journal {
            PackageTransaction::clear(self.extensions_root)?;
            self.has_journal = false;
        }
        Ok(())
    }

    /// Clear the transaction journal immediately after durable DB+registry commit,
    /// then clean up backup directories best-effort so locked files cannot wedge future startups.
    fn commit_and_cleanup(
        &mut self,
        managed_parent: &Path,
        backup_path: Option<&Path>
    ) -> Result<(), ExtensionPackageError> {
        self.clear_journal()?;
        if let Some(backup_path) = backup_path
            && let Ok(canonical_parent) = fs::canonicalize(managed_parent)
        {
            _cleanup_backup_dir(&canonical_parent, backup_path);
        }
        Ok(())
    }
}

fn _cleanup_backup_dir(canonical_parent: &Path, path: &Path) {
    match _path_exists_no_follow(path) {
        Ok(false) => return,
        Ok(true) => {}
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                %error,
                "failed to inspect committed package backup directory"
            );
            return;
        }
    }
    if let Err(error) = _validate_managed_directory(canonical_parent, path) {
        tracing::warn!(
            path = %path.display(),
            %error,
            "skipping cleanup of unmanaged package backup directory"
        );
        return;
    }
    if let Err(error) = fs::remove_dir_all(path) {
        tracing::warn!(
            path = %path.display(),
            %error,
            "failed to remove committed package backup directory"
        );
    }
}

fn _rollback_registry_and_artifact(
    operation_error: ExtensionPackageError,
    registry: &ExtensionRegistryTransaction,
    guard: &mut PackageMutationGuard<'_>,
    live_path: &Path,
    backup_path: &Path
) -> ExtensionPackageError {
    let mut errors = vec![operation_error.to_string()];
    if let Err(rollback) = registry.rollback() {
        errors.push(format!("configuration rollback failed: {rollback}"));
    }
    if let Err(rollback) = guard.rollback_directory(live_path, backup_path) {
        errors.push(format!("artifact rollback failed: {rollback}"));
    }
    if errors.len() == 1 {
        operation_error
    } else {
        ExtensionPackageError::Config(errors.join("; "))
    }
}

fn _backup_name<'a>(path: &'a Path, label: &str) -> Result<&'a str, ExtensionPackageError> {
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            ExtensionPackageError::Manifest(format!("{label} backup name is not valid UTF-8"))
        })
}

fn _validate_package_operation(
    operation: PackageOperation,
    package_version: &str,
    previous: Option<&StoredExtension>
) -> Result<(), ExtensionPackageError> {
    let Some(previous) = previous else {
        return if operation == PackageOperation::Install {
            Ok(())
        } else {
            Err(ExtensionPackageError::Manifest(
                "update requires an installed external extension".to_owned()
            ))
        };
    };
    let current = previous.version.as_deref().ok_or_else(|| {
        ExtensionPackageError::Manifest("installed extension has no current version".to_owned())
    })?;
    let current = Version::parse(current)
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    let package = Version::parse(package_version)
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    match operation {
        PackageOperation::Install if package != current => Err(ExtensionPackageError::Manifest(
            "extension is already installed; use update for a different version".to_owned()
        )),
        PackageOperation::Update if package < current => Err(ExtensionPackageError::Manifest(
            format!("update cannot downgrade extension from {current} to {package}")
        )),
        PackageOperation::Install | PackageOperation::Update => Ok(())
    }
}

fn _prepare_extension_root(
    extensions_root: &Path,
    extension_id: &str
) -> Result<PathBuf, ExtensionPackageError> {
    let canonical_root = fs::canonicalize(extensions_root)?;
    let extension_root = extensions_root.join(extension_id);
    if _path_exists_no_follow(&extension_root)? {
        _validate_managed_directory(&canonical_root, &extension_root)?;
    } else {
        fs::create_dir(&extension_root)?;
        let canonical_extension = fs::canonicalize(&extension_root)?;
        validate_managed_path(&canonical_root, &canonical_extension)?;
    }
    Ok(extension_root)
}

fn _validate_version_directory(
    extensions_root: &Path,
    version_root: &Path
) -> Result<(), ExtensionPackageError> {
    let canonical_root = fs::canonicalize(extensions_root)?;
    _validate_managed_directory(&canonical_root, version_root)?;
    let digest = version_root.join(".package.sha256");
    let digest_metadata = fs::symlink_metadata(&digest)?;
    if !digest_metadata.file_type().is_file() || digest_metadata.file_type().is_symlink() {
        return Err(ExtensionPackageError::Manifest(
            "extension digest marker is not a managed file".to_owned()
        ));
    }
    Ok(())
}

fn _rollback_version(
    extensions_root: &Path,
    version_root: &Path,
    replaced_root: Option<&Path>
) -> Result<(), ExtensionPackageError> {
    let canonical_root = fs::canonicalize(extensions_root)?;
    if _path_exists_no_follow(version_root)? {
        _validate_managed_directory(&canonical_root, version_root)?;
        fs::remove_dir_all(version_root)?;
    }
    if let Some(replaced) = replaced_root {
        _validate_managed_directory(&canonical_root, replaced)?;
        fs::rename(replaced, version_root)?;
    }
    Ok(())
}

fn _path_exists_no_follow(path: &Path) -> Result<bool, ExtensionPackageError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into())
    }
}

fn _is_regular_file_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|meta| meta.file_type().is_file() && !meta.file_type().is_symlink())
}

fn _validate_managed_directory(
    canonical_root: &Path,
    path: &Path
) -> Result<PathBuf, ExtensionPackageError> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        return Err(ExtensionPackageError::Manifest(
            "extension path is not a managed directory".to_owned()
        ));
    }
    let canonical = fs::canonicalize(path)?;
    validate_managed_path(canonical_root, &canonical)?;
    Ok(canonical)
}
