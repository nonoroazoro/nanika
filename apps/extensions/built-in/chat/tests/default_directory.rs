#[test]
fn each_default_choice_creates_an_empty_directory_without_reusing_existing_work() {
    let first = super::create(&std::env::temp_dir()).unwrap();
    let marker = first.join("preserved.txt");
    std::fs::write(&marker, "accepted work").unwrap();
    let second = super::create(&std::env::temp_dir()).unwrap();
    assert_ne!(first, second);
    assert!(second.is_absolute());
    assert_eq!(std::fs::read_dir(&second).unwrap().count(), 0);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "accepted work");
    std::fs::remove_file(marker).unwrap();
    std::fs::remove_dir(first).unwrap();
    std::fs::remove_dir(second).unwrap();
}

#[test]
fn invalid_temporary_roots_fail_without_creating_a_fallback_directory() {
    assert!(super::create(std::path::Path::new("relative-root")).is_err());
    let root = super::create(&std::env::temp_dir()).unwrap();
    let file = root.join("existing-file");
    std::fs::write(&file, "preserved").unwrap();
    assert!(super::create(&file).is_err());
    assert!(super::create(&root.join("missing")).is_err());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "preserved");
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn missing_owned_workspace_is_restored_without_replacing_user_directories() {
    let root = super::create(&std::env::temp_dir()).unwrap();
    let owned = super::create(&root).unwrap();
    std::fs::remove_dir(&owned).unwrap();
    super::restore(&root, &owned).unwrap();
    assert!(owned.is_dir());
    let marker = owned.join("work.txt");
    std::fs::write(&marker, "preserved").unwrap();
    super::restore(&root, &owned).unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "preserved");
    let missing = root.join("project");
    assert!(super::restore(&root, &missing).is_err());
    assert!(!missing.exists());
    std::fs::remove_file(&marker).unwrap();
    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&root).unwrap();
}

#[test]
fn external_cleanup_of_temporary_parent_is_repaired_on_use() {
    let root = super::create(&std::env::temp_dir()).unwrap();
    let owned = super::create(&root).unwrap();
    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&root).unwrap();
    super::restore(&root, &owned).unwrap();
    assert!(owned.is_dir());
    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&root).unwrap();
}

#[test]
fn allocate_returns_unique_ephemeral_paths_without_disk_io_and_restore_materializes_them() {
    let root = super::create(&std::env::temp_dir()).unwrap();
    let first = super::allocate(&root).unwrap();
    let second = super::allocate(&root).unwrap();
    assert_ne!(first, second);
    assert!(!first.exists());
    assert!(!second.exists());
    assert!(
        first
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(super::is_ephemeral_name)
    );
    super::restore(&root, &first).unwrap();
    assert!(first.is_dir());
    std::fs::remove_dir(&first).unwrap();
    std::fs::remove_dir(&root).unwrap();
}
