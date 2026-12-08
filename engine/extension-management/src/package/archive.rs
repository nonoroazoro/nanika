use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use zip::{CompressionMethod, ZipArchive};

use crate::ExtensionPackageError;

pub(crate) const MAX_PACKAGE_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const MAX_EXPANDED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 4_096;
const MAX_COMPRESSION_RATIO: u64 = 100;
const RATIO_CHECK_THRESHOLD_BYTES: u64 = 1024 * 1024;

pub(crate) fn validate_package_path(path: &Path) -> Result<(), ExtensionPackageError> {
    if path.extension().and_then(|value| value.to_str()) != Some("nanika") {
        return Err(ExtensionPackageError::Manifest(
            "extension package must use the .nanika suffix".to_owned()
        ));
    }
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(ExtensionPackageError::Manifest(
            "extension package path must be a regular file".to_owned()
        ));
    }
    let size = metadata.len();
    if size == 0 || size > MAX_PACKAGE_BYTES {
        return Err(ExtensionPackageError::Manifest(format!(
            "package size must be between 1 and {MAX_PACKAGE_BYTES} bytes"
        )));
    }
    Ok(())
}

pub(crate) fn extract_package(
    path: &Path,
    destination: &Path
) -> Result<(), ExtensionPackageError> {
    extract_package_with_limit(path, destination, MAX_EXPANDED_BYTES)
}

pub(crate) fn extract_package_with_limit(
    path: &Path,
    destination: &Path,
    max_expanded_bytes: u64
) -> Result<(), ExtensionPackageError> {
    let file = File::open(path)?;
    let archive_size = file.metadata()?.len();
    let mut archive = ZipArchive::new(file)?;
    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err(ExtensionPackageError::Manifest(format!(
            "package must contain between 1 and {MAX_ENTRIES} entries"
        )));
    }
    let mut expanded = 0_u64;
    let mut total_compressed = 0_u64;
    let mut names = HashSet::new();
    let mut directories = HashSet::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(ExtensionPackageError::Manifest(
                "package uses an unsupported compression method".to_owned()
            ));
        }
        total_compressed = total_compressed.saturating_add(entry.compressed_size());
        if entry.compressed_size() > archive_size {
            return Err(ExtensionPackageError::Manifest(
                "package entry compressed size exceeds archive size".to_owned()
            ));
        }
        if total_compressed > archive_size {
            return Err(ExtensionPackageError::Manifest(
                "package compressed entries exceed archive size".to_owned()
            ));
        }
        // Fast-fail on declared metadata, then enforce the real limit during streaming copy.
        _check_entry_limits(
            entry.size(),
            entry.compressed_size(),
            expanded,
            max_expanded_bytes
        )?;
        let relative = entry.enclosed_name().ok_or_else(|| {
            ExtensionPackageError::Manifest("package contains an unsafe path".to_owned())
        })?;
        validate_relative_path(&relative)?;
        let collision_key = relative
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        if !names.insert(collision_key) {
            return Err(ExtensionPackageError::Manifest(
                "package contains colliding paths".to_owned()
            ));
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(ExtensionPackageError::Manifest(
                "package symlinks are not allowed".to_owned()
            ));
        }
        let output = destination.join(&relative);
        if entry.is_dir() {
            _ensure_package_directories(destination, &relative, &mut directories)?;
            continue;
        }
        if let Some(parent) = relative.parent() {
            _ensure_package_directories(destination, parent, &mut directories)?;
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output)
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    ExtensionPackageError::Manifest(
                        "package contains filesystem-colliding paths".to_owned()
                    )
                } else {
                    error.into()
                }
            })?;
        let remaining = max_expanded_bytes.saturating_sub(expanded);
        let compressed_size = entry.compressed_size();
        let ratio_limit = RATIO_CHECK_THRESHOLD_BYTES
            .max(compressed_size.max(1).saturating_mul(MAX_COMPRESSION_RATIO));
        let entry_limit = remaining.min(ratio_limit);
        // Bound the actual decompressed stream by both expanded budget and compression ratio
        // so forged header sizes cannot fill disk before ratio rejection.
        let copied = std::io::copy(
            &mut (&mut entry).take(entry_limit.saturating_add(1)),
            &mut file
        )?;
        use std::io::Write as _;
        file.flush()?;
        if copied > remaining {
            return Err(ExtensionPackageError::Manifest(
                "package exceeds the expanded size limit".to_owned()
            ));
        }
        _check_entry_limits(copied, compressed_size, expanded, max_expanded_bytes)?;
        expanded = expanded.saturating_add(copied);
    }
    Ok(())
}

pub(crate) fn validate_relative_path(path: &Path) -> Result<(), ExtensionPackageError> {
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(ExtensionPackageError::Manifest(
            "package path is not a safe relative path".to_owned()
        ));
    }
    Ok(())
}

fn _check_entry_limits(
    uncompressed: u64,
    compressed: u64,
    expanded_so_far: u64,
    max_expanded_bytes: u64
) -> Result<(), ExtensionPackageError> {
    if uncompressed > RATIO_CHECK_THRESHOLD_BYTES
        && uncompressed > compressed.max(1).saturating_mul(MAX_COMPRESSION_RATIO)
    {
        return Err(ExtensionPackageError::Manifest(
            "package entry exceeds the compression ratio limit".to_owned()
        ));
    }
    if expanded_so_far.saturating_add(uncompressed) > max_expanded_bytes {
        return Err(ExtensionPackageError::Manifest(
            "package exceeds the expanded size limit".to_owned()
        ));
    }
    Ok(())
}

fn _ensure_package_directories(
    root: &Path,
    relative: &Path,
    directories: &mut HashSet<PathBuf>
) -> Result<(), ExtensionPackageError> {
    let mut current = PathBuf::new();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return Err(ExtensionPackageError::Manifest(
                "package contains an unsafe directory path".to_owned()
            ));
        };
        current.push(component);
        if directories.insert(current.clone()) {
            fs::create_dir(root.join(&current)).map_err(|error| {
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    ExtensionPackageError::Manifest(
                        "package contains filesystem-colliding paths".to_owned()
                    )
                } else {
                    error.into()
                }
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/package/archive.rs"]
mod tests;
