use std::path::{Component, Path, PathBuf};

/// Validates host-selected or native-dropped composer file attachments before extension admission.
pub(crate) fn validate_composer_files(
    paths: Vec<PathBuf>
) -> Result<Vec<nanika_protocol::ConversationPromptPart>, String> {
    if paths.len() > 16 {
        return Err("Attach up to 16 files at a time.".into());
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
                return Err("Attachment paths must be canonical local paths.".into());
            }
            _reject_symlinks(&path)?;
            let link_meta = std::fs::symlink_metadata(&path)
                .map_err(|_| "Only accessible local files can be attached.")?;
            if !link_meta.is_file() {
                return Err("Only files can be attached.".into());
            }
            let canonical = std::fs::canonicalize(&path)
                .map_err(|_| "Only accessible local files can be attached.")?;
            let metadata = std::fs::metadata(&canonical)
                .map_err(|_| "Only accessible local files can be attached.")?;
            if !metadata.is_file() {
                return Err("Only files can be attached.".into());
            }
            let name = canonical
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or("Invalid attachment name.")?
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
                .ok_or("Invalid attachment path.")?
                .to_owned();
            let part = nanika_protocol::ConversationPromptPart::File {
                id: format!("file-{index}"),
                name,
                path,
                size: metadata.len(),
                image
            };
            part.validate()?;
            Ok(part)
        })
        .collect()
}

fn _reject_symlinks(path: &Path) -> Result<(), String> {
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component);
        if matches!(component, Component::Normal(_)) {
            let meta = std::fs::symlink_metadata(&prefix)
                .map_err(|_| "Only accessible local files can be attached.")?;
            if meta.file_type().is_symlink() && !_is_system_root_symlink(&prefix) {
                return Err("Symbolic links cannot be attached.".into());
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
