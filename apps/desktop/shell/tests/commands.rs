#[test]
fn composer_files_validate_native_paths_and_bound_batches() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root.join("Cargo.toml");
    let parts = super::validate_composer_files(vec![file.clone()]).unwrap();
    assert!(
        matches!(&parts[0], nanika_protocol::ConversationPromptPart::File { name, size, image, .. } if name == "Cargo.toml" && *size > 0 && !image)
    );
    assert!(super::validate_composer_files(vec![file; 17]).is_err());
    assert!(super::validate_composer_files(vec![root.clone()]).is_err());
    assert!(super::validate_composer_files(vec!["relative.txt".into()]).is_err());
    assert!(super::validate_composer_files(vec![root.join("missing-attachment-fixture")]).is_err());
    assert!(
        super::validate_composer_files(Vec::new())
            .unwrap()
            .is_empty()
    );
}
