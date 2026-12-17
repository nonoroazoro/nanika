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
fn invalid_workspace_roots_fail_without_creating_a_fallback_directory() {
    assert!(super::create(std::path::Path::new("relative-root")).is_err());
    assert!(super::allocate(std::path::Path::new("relative-root")).is_err());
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
    let outer = super::create(&std::env::temp_dir()).unwrap();
    let workspaces_root = outer.join("workspaces");
    let owned = super::allocate(&workspaces_root).unwrap();
    super::restore(&workspaces_root, &owned).unwrap();
    assert!(owned.is_dir());

    std::fs::remove_dir(&owned).unwrap();
    super::restore(&workspaces_root, &owned).unwrap();
    assert!(owned.is_dir());

    let marker = owned.join("work.txt");
    std::fs::write(&marker, "preserved").unwrap();
    super::restore(&workspaces_root, &owned).unwrap();
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "preserved");

    // Any direct single-segment child in the dedicated workspaces directory stays restorable across ID formats.
    let legacy_named = workspaces_root.join("legacy-session-id");
    assert!(super::is_owned(&workspaces_root, &legacy_named));
    super::restore(&workspaces_root, &legacy_named).unwrap();
    assert!(legacy_named.is_dir());

    // Directories outside workspaces_root, nested children, and traversal paths are rejected.
    let user_project = outer.join("project");
    assert!(!super::is_owned(&workspaces_root, &user_project));
    assert!(super::restore(&workspaces_root, &user_project).is_err());
    assert!(!user_project.exists());

    let nested = owned.join("nested");
    assert!(!super::is_owned(&workspaces_root, &nested));
    assert!(super::restore(&workspaces_root, &nested).is_err());

    let traversal = workspaces_root.join("..").join("escaped");
    assert!(!super::is_owned(&workspaces_root, &traversal));
    assert!(super::restore(&workspaces_root, &traversal).is_err());

    std::fs::remove_file(&marker).unwrap();
    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&legacy_named).unwrap();
    std::fs::remove_dir(&workspaces_root).unwrap();
    std::fs::remove_dir(&outer).unwrap();
}

#[test]
fn external_cleanup_of_workspace_parent_is_repaired_on_use() {
    let outer = super::create(&std::env::temp_dir()).unwrap();
    let workspaces_root = outer.join("workspaces");
    let owned = super::allocate(&workspaces_root).unwrap();
    super::restore(&workspaces_root, &owned).unwrap();
    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&workspaces_root).unwrap();

    super::restore(&workspaces_root, &owned).unwrap();
    assert!(owned.is_dir());

    std::fs::remove_dir(&owned).unwrap();
    std::fs::remove_dir(&workspaces_root).unwrap();
    std::fs::remove_dir(&outer).unwrap();
}

#[test]
fn allocate_returns_unique_uuid_paths_without_disk_io_and_restore_materializes_them() {
    let root = super::create(&std::env::temp_dir()).unwrap();
    let first = super::allocate(&root).unwrap();
    let second = super::allocate(&root).unwrap();
    assert_ne!(first, second);
    assert!(!first.exists());
    assert!(!second.exists());
    assert!(super::is_owned(&root, &first));
    let name = first.file_name().and_then(|value| value.to_str()).unwrap();
    assert!(uuid::Uuid::parse_str(name).is_ok());
    super::restore(&root, &first).unwrap();
    assert!(first.is_dir());
    std::fs::remove_dir(&first).unwrap();
    std::fs::remove_dir(&root).unwrap();
}
