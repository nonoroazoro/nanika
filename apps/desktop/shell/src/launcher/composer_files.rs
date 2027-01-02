use std::path::{Component, Path, PathBuf};

use nanika_host::{OperationError, OperationErrorCode as Code};

const MAX_ATTACHMENT_BYTES: u64 = 64 * 1024 * 1024;

/// Validates host-selected or native-dropped composer file attachments before extension admission.
pub(crate) fn validate_composer_files(
    paths: Vec<PathBuf>
) -> Result<Vec<nanika_protocol::ConversationPromptPart>, OperationError> {
    if paths.len() > 16 {
        return Err(OperationError::new(Code::AttachmentLimitExceeded));
    }
    paths
        .into_iter()
        .enumerate()
        .map(|(index, path)| {
            if !path.is_absolute()
                || path
                    .components()
                    .any(|component| matches!(component, Component::ParentDir))
            {
                return Err(OperationError::new(Code::AttachmentUnavailable));
            }
            _reject_symlinks(&path)?;
            let link_meta = std::fs::symlink_metadata(&path)
                .map_err(|_| OperationError::new(Code::AttachmentUnavailable))?;
            if !link_meta.is_file() {
                return Err(OperationError::new(Code::AttachmentNotFile));
            }
            let canonical = std::fs::canonicalize(&path)
                .map_err(|_| OperationError::new(Code::AttachmentUnavailable))?;
            let metadata = std::fs::metadata(&canonical)
                .map_err(|_| OperationError::new(Code::AttachmentUnavailable))?;
            if !metadata.is_file() {
                return Err(OperationError::new(Code::AttachmentNotFile));
            }
            if metadata.len() > MAX_ATTACHMENT_BYTES {
                return Err(OperationError::new(Code::AttachmentTooLarge));
            }
            let name = canonical
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or_else(|| OperationError::new(Code::AttachmentUnavailable))?
                .to_owned();
            let image = canonical
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|extension| {
                    matches!(
                        extension.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "gif" | "webp"
                    )
                });
            let path = canonical
                .to_str()
                .ok_or_else(|| OperationError::new(Code::AttachmentUnavailable))?
                .to_owned();
            let part = nanika_protocol::ConversationPromptPart::File {
                id: format!("file-{index}"),
                name,
                path,
                size: metadata.len(),
                image
            };
            part.validate().map_err(|reason| {
                tracing::debug!(%reason, "composer attachment rejected by protocol bounds");
                OperationError::new(Code::AttachmentUnavailable)
            })?;
            Ok(part)
        })
        .collect()
}

fn _reject_symlinks(path: &Path) -> Result<(), OperationError> {
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component);
        if matches!(component, Component::Normal(_)) {
            let meta = std::fs::symlink_metadata(&prefix)
                .map_err(|_| OperationError::new(Code::AttachmentUnavailable))?;
            if meta.file_type().is_symlink() && !_is_system_root_symlink(&prefix) {
                return Err(OperationError::new(Code::AttachmentSymlinkUnsupported));
            }
        }
    }
    Ok(())
}

fn _is_system_root_symlink(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        path == Path::new("/tmp") || path == Path::new("/var") || path == Path::new("/etc")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

#[cfg(test)]
#[path = "../../tests/launcher/composer_files.rs"]
mod tests;
