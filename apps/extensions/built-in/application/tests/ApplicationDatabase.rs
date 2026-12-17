use crate::ApplicationEntryData;
use crate::{ApplicationArguments, ApplicationDatabase, ApplicationEntry};
use std::io::{Seek, Write};
use std::path::PathBuf;

#[test]
fn root_commits_preserve_unrelated_records_and_survive_reopen() {
    let root = test_root("root-commits");
    let path = root.join("application.db");
    let mut database = ApplicationDatabase::open(&path).unwrap();
    database
        .commit_source("root", &[entry("first"), entry("unrelated")], &[])
        .unwrap();
    database
        .commit_source("root", &[entry("replacement")], &["first".to_owned()])
        .unwrap();
    drop(database);
    let database = ApplicationDatabase::open(&path).unwrap();
    let entries = database.load_entries().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|entry| entry.entry_id == "unrelated"));
    assert!(entries.iter().any(|entry| entry.entry_id == "replacement"));
    drop(database);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_root_upsert_rolls_back_its_deletions() {
    let root = test_root("root-rollback");
    let mut database = ApplicationDatabase::open(root.join("application.db")).unwrap();
    database
        .commit_source("root", &[entry("retained")], &[])
        .unwrap();
    let mut invalid = entry("invalid");
    invalid.display_name.clear();
    assert!(
        database
            .commit_source("root", &[invalid], &["retained".to_owned()])
            .is_err()
    );
    assert_eq!(database.load_entries().unwrap()[0].entry_id, "retained");
    drop(database);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn corrupt_application_table_fails_explicitly() {
    let root = test_root("corrupt-table");
    let path = root.join("application.db");
    let mut database = ApplicationDatabase::open(&path).expect("database should open");
    database
        .commit_source("root", &[entry("app.corrupt")], &[])
        .expect("application row should persist");
    drop(database);
    let connection = rusqlite::Connection::open(&path).expect("database should reopen");
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .expect("database should checkpoint");
    let page_size = connection
        .query_row("PRAGMA page_size", [], |row| row.get::<_, i64>(0))
        .expect("page size should load") as u64;
    let root_page = connection
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = 'app_sources'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .expect("application table root should load") as u64;
    drop(connection);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("database should be writable");
    file.seek(std::io::SeekFrom::Start(
        root_page.saturating_sub(1).saturating_mul(page_size)
    ))
    .expect("table page should be seekable");
    file.write_all(&[0xff])
        .expect("table page should be corrupted");
    drop(file);

    let result = ApplicationDatabase::open(&path)
        .and_then(|database| database.load_entries().map(|_| database));
    assert!(result.is_err());
    std::fs::remove_dir_all(root).expect("test root should be removable");
}

fn entry(entry_id: &str) -> ApplicationEntry {
    ApplicationEntry::new(ApplicationEntryData {
        localized_names: Default::default(),
        entry_id: entry_id.to_owned(),
        source_key: "source".to_owned(),
        display_name: "Example".to_owned(),
        normalized_name: "example".to_owned(),
        normalized_tokens: "example".to_owned(),
        launch_kind: "executable".to_owned(),
        target_path: "example.exe".to_owned(),
        arguments_json: ApplicationArguments::empty()
            .to_json()
            .expect("arguments should encode"),
        icon_key: "fallback".to_owned(),
        icon_source: None,
        priority: 0
    })
}

fn test_root(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("nanika-application-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("test root should exist");
    root
}

#[test]
fn native_icon_identity_round_trips_and_rejects_unknown_variants() {
    let root = test_root("native-icon");
    let path = root.join("application.db");
    let mut database = ApplicationDatabase::open(&path).unwrap();
    let mut app = entry("registered-app");
    app.launch_kind = "windows-packaged".into();
    app.target_path = "Example.App_123456789abcd!Main".into();
    app.icon_source = Some(crate::ApplicationIconSource::WindowsApplication {
        app_user_model_id: app.target_path.clone(),
        package_full_name: "Example.App_1.0.0.0_x64__123456789abcd".into()
    });
    database
        .commit_source("native:windows.packaged", &[app.clone()], &[])
        .unwrap();
    assert_eq!(database.load_entries().unwrap(), vec![app]);
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute(
            "UPDATE app_sources SET icon_source = ?1",
            [r#"{"kind":"unknown"}"#]
        )
        .unwrap();
    assert!(database.load_entries().is_err());
    drop(connection);
    drop(database);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn corrupt_or_mismatched_cache_database_resets_cleanly() {
    let root = test_root("cache-reset");
    let path = root.join("application.db");
    std::fs::write(&path, b"corrupt sqlite cache").unwrap();

    let database = ApplicationDatabase::open(&path).unwrap();
    assert!(database.load_entries().unwrap().is_empty());
    drop(database);

    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    drop(connection);

    let reopened = ApplicationDatabase::open(&path).unwrap();
    assert!(reopened.load_entries().unwrap().is_empty());
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}
