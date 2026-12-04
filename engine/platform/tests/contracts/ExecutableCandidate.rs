use crate::ExecutableCandidate;
use std::io::ErrorKind;
use std::path::Path;

#[test]
fn relative_paths_and_directories_are_not_installations() {
    assert_eq!(
        ExecutableCandidate::inspect(Path::new("agent"))
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(
        ExecutableCandidate::inspect(&std::env::temp_dir())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
}

#[cfg(target_os = "macos")]
#[test]
fn explicit_paths_preserve_symlinks_and_reject_stale_or_nonexecutable_files() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = std::env::temp_dir().join(format!(
        "nanika-executable-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let result = std::panic::catch_unwind(|| {
        let binary = root.join("provider binary 中文");
        let selected = root.join("selected shim");
        std::fs::write(&binary, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            ExecutableCandidate::inspect(&binary).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        symlink(&binary, &selected).unwrap();
        let candidate = ExecutableCandidate::inspect(&selected).unwrap();
        assert_eq!(candidate.launch_path, selected);
        assert_eq!(
            candidate.canonical_path,
            std::fs::canonicalize(&binary).unwrap()
        );
        std::fs::remove_file(&binary).unwrap();
        assert_eq!(
            ExecutableCandidate::inspect(&selected).unwrap_err().kind(),
            ErrorKind::NotFound
        );
    });
    std::fs::remove_dir_all(root).unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}
