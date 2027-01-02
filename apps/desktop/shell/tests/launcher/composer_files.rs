#[test]
fn composer_files_validate_native_paths_and_bound_batches() {
    use nanika_host::{OperationError, OperationErrorCode as Code};

    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("Cargo.toml");
    let parts = super::validate_composer_files(vec![file.clone()]).unwrap();
    assert!(
        matches!(&parts[0], nanika_protocol::ConversationPromptPart::File { name, size, image, .. } if name == "Cargo.toml" && *size > 0 && !image)
    );
    assert_eq!(
        super::validate_composer_files(vec![file; 17]).unwrap_err(),
        OperationError::new(Code::AttachmentLimitExceeded)
    );
    assert_eq!(
        super::validate_composer_files(vec![root.clone()]).unwrap_err(),
        OperationError::new(Code::AttachmentNotFile)
    );
    assert_eq!(
        super::validate_composer_files(vec!["relative.txt".into()]).unwrap_err(),
        OperationError::new(Code::AttachmentUnavailable)
    );
    assert_eq!(
        super::validate_composer_files(vec![root.join("missing-attachment-fixture")]).unwrap_err(),
        OperationError::new(Code::AttachmentUnavailable)
    );
    assert!(
        super::validate_composer_files(Vec::new())
            .unwrap()
            .is_empty()
    );

    let temp = std::env::temp_dir().join(format!(
        "nanika-composer-files-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    let real = temp.join("secret.txt");
    std::fs::write(&real, b"hello").unwrap();
    let dotdot = temp.join("sub").join("..").join("secret.txt");
    std::fs::create_dir_all(temp.join("sub")).unwrap();
    assert_eq!(
        super::validate_composer_files(vec![dotdot]).unwrap_err(),
        OperationError::new(Code::AttachmentUnavailable)
    );

    let oversized = temp.join("oversized.bin");
    let oversized_file = std::fs::File::create(&oversized).unwrap();
    oversized_file.set_len(64 * 1024 * 1024 + 1).unwrap();
    drop(oversized_file);
    assert_eq!(
        super::validate_composer_files(vec![oversized]).unwrap_err(),
        OperationError::new(Code::AttachmentTooLarge)
    );

    #[cfg(unix)]
    {
        let link = temp.join("spoof.png");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            super::validate_composer_files(vec![link]).unwrap_err(),
            OperationError::new(Code::AttachmentSymlinkUnsupported)
        );

        let target_dir = temp.join("target_dir");
        std::fs::create_dir_all(&target_dir).unwrap();
        let nested = target_dir.join("inner.txt");
        std::fs::write(&nested, b"secret").unwrap();
        let dir_link = temp.join("dir_link");
        std::os::unix::fs::symlink(&target_dir, &dir_link).unwrap();
        assert_eq!(
            super::validate_composer_files(vec![dir_link.join("inner.txt")]).unwrap_err(),
            OperationError::new(Code::AttachmentSymlinkUnsupported)
        );
    }

    let valid = super::validate_composer_files(vec![real.clone()]).unwrap();
    assert!(matches!(
        &valid[0],
        nanika_protocol::ConversationPromptPart::File { path, .. }
            if path == std::fs::canonicalize(&real).unwrap().to_str().unwrap()
    ));
    let _ = std::fs::remove_dir_all(temp);
}
