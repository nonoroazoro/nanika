use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::Connection;
use serde_json::json;

use crate::{ExtensionStateError, ExtensionStateStore};

#[test]
fn absent_state_reopens_and_lost_acknowledgement_does_not_duplicate_write() {
    _with_database(|path| {
        let mut store = _open(path, "com.nanika.chat");
        assert_eq!(store.read().unwrap().revision, 0);
        assert_eq!(store.read().unwrap().value, json!({}));
        let value = json!({"codex": {"nativeSessionId": "native-一"}});
        let _lost_reply = store.replace(0, 1, &value).unwrap();
        drop(store);
        let mut reopened = _open(path, "com.nanika.chat");
        let saved = reopened.read().unwrap();
        assert_eq!(saved.revision, 1);
        assert_eq!(saved.value, value);
        assert!(matches!(
            reopened.replace(0, 1, &value),
            Err(ExtensionStateError::Conflict {
                current_revision: 1
            })
        ));
        assert_eq!(reopened.read().unwrap(), saved);
    });
}

#[test]
fn namespaces_are_independent_and_invalid_scope_does_not_create_storage() {
    _with_database(|path| {
        for id in ["../escape", "", "com/nanika"] {
            assert!(matches!(
                ExtensionStateStore::open(path, id, 1024),
                Err(ExtensionStateError::InvalidScope)
            ));
        }
        for limit in [0, 65_537] {
            assert!(matches!(
                ExtensionStateStore::open(path, "com.nanika.chat", limit),
                Err(ExtensionStateError::InvalidScope)
            ));
        }
        assert!(!path.exists());
        let mut first = _open(path, "com.nanika.chat");
        let other_path = path.with_file_name("other.db");
        let mut second = _open(&other_path, "com.example.other");
        first
            .replace(0, 1, &json!({"nativeSessionId": "first"}))
            .unwrap();
        assert_eq!(second.read().unwrap().revision, 0);
        second
            .replace(0, 1, &json!({"nativeSessionId": "second"}))
            .unwrap();
        assert_eq!(first.read().unwrap().value["nativeSessionId"], "first");
        assert_eq!(second.read().unwrap().value["nativeSessionId"], "second");
        assert!(matches!(
            _open(path, "com.example.other").read(),
            Err(ExtensionStateError::InvalidScope)
        ));
        // An active write transaction in one extension must not lock another extension.
        let lock = Connection::open(path).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        second
            .replace(1, 1, &json!({"nativeSessionId": "independent"}))
            .unwrap();
        lock.execute_batch("ROLLBACK").unwrap();
    });
}

#[test]
fn invalid_and_oversized_replacement_preserves_state() {
    _with_database(|path| {
        let mut store = ExtensionStateStore::open(path, "com.nanika.chat", 32).unwrap();
        let original = store.replace(0, 1, &json!({"id": "original"})).unwrap();
        for value in [json!(null), json!([]), json!({"id": "界".repeat(20)})] {
            assert!(matches!(
                store.replace(1, 1, &value),
                Err(ExtensionStateError::InvalidDocument)
            ));
            assert_eq!(store.read().unwrap(), original);
        }
    });
}

#[test]
fn concurrent_replacements_have_one_winner_and_one_revision_conflict() {
    _with_database(|path| {
        let first = _open(path, "com.nanika.chat");
        let second = _open(path, "com.nanika.chat");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let workers = [first, second]
            .into_iter()
            .enumerate()
            .map(|(index, mut store)| {
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    store.replace(0, 1, &json!({"winner": index}))
                })
            })
            .collect::<Vec<_>>();
        let results = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter(|result| matches!(
                    result,
                    Err(ExtensionStateError::Conflict {
                        current_revision: 1
                    })
                ))
                .count(),
            1
        );
        let winner = results.into_iter().find_map(Result::ok).unwrap();
        assert_eq!(_open(path, "com.nanika.chat").read().unwrap(), winner);
    });
}

#[test]
fn failed_write_rolls_back_without_incrementing_revision() {
    _with_database(|path| {
        let mut store = _open(path, "com.nanika.chat");
        let original = store.replace(0, 1, &json!({"id": "original"})).unwrap();
        let control = Connection::open(path).unwrap();
        control
            .execute_batch(
                "CREATE TRIGGER fail_state_write BEFORE UPDATE ON extension_state
             BEGIN SELECT RAISE(ABORT, 'injected write failure'); END;"
            )
            .unwrap();
        assert!(matches!(
            store.replace(1, 1, &json!({"id": "replacement"})),
            Err(ExtensionStateError::Storage(_))
        ));
        assert_eq!(store.read().unwrap(), original);
        control
            .execute_batch("DROP TRIGGER fail_state_write")
            .unwrap();
        assert_eq!(
            store
                .replace(1, 1, &json!({"id": "replacement"}))
                .unwrap()
                .revision,
            2
        );
    });
}

#[test]
fn damaged_document_and_exhausted_revision_are_not_overwritten() {
    _with_database(|path| {
        let mut store = _open(path, "com.nanika.chat");
        store.replace(0, 1, &json!({})).unwrap();
        let control = Connection::open(path).unwrap();
        control
            .execute_batch("PRAGMA ignore_check_constraints=ON;")
            .unwrap();
        for document in ["not JSON".to_owned(), " ".repeat(65_537)] {
            control
                .execute("UPDATE extension_state SET value=?1", [&document])
                .unwrap();
            assert!(matches!(
                store.read(),
                Err(ExtensionStateError::InvalidDocument)
            ));
            assert!(matches!(
                store.replace(1, 1, &json!({})),
                Err(ExtensionStateError::InvalidDocument)
            ));
            let unchanged: String = control
                .query_row("SELECT value FROM extension_state", [], |row| row.get(0))
                .unwrap();
            assert_eq!(unchanged, document);
        }
        control
            .execute_batch("UPDATE extension_state SET value='{}', revision=9007199254740991")
            .unwrap();
        assert!(matches!(
            store.replace(9_007_199_254_740_991, 1, &json!({})),
            Err(ExtensionStateError::RevisionExhausted)
        ));
    });
}

#[test]
fn schema_mismatch_is_preserved_and_schema_version_remains_one() {
    _with_database(|path| {
        drop(_open(path, "com.nanika.chat"));
        let control = Connection::open(path).unwrap();
        let version: u32 = control
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        control
            .execute_batch(
                "CREATE TABLE unknown (value TEXT); INSERT INTO unknown VALUES ('retained');"
            )
            .unwrap();
        assert!(matches!(
            ExtensionStateStore::open(path, "com.nanika.chat", 1024),
            Err(ExtensionStateError::Storage(_))
        ));
        let retained: String = control
            .query_row("SELECT value FROM unknown", [], |row| row.get(0))
            .unwrap();
        assert_eq!(retained, "retained");
    });
}

#[test]
fn state_connections_require_full_commit_synchronization() {
    _with_database(|path| {
        let store = _open(path, "com.nanika.chat");
        let synchronous: u32 = store
            ._connection
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .unwrap();
        let fullfsync: bool = store
            ._connection
            .query_row("PRAGMA fullfsync", [], |row| row.get(0))
            .unwrap();
        let journal: String = store
            ._connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(synchronous, 2);
        assert!(fullfsync);
        assert_eq!(journal, "wal");
    });
}

#[test]
fn process_exit_before_commit_preserves_previous_selection() {
    _with_database(|path| {
        let mut store = _open(path, "com.nanika.chat");
        let original = store.replace(0, 1, &json!({"id": "original"})).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "extension_state_store::tests::interrupted_writer_child"
            ])
            .env("NANIKA_STATE_TEST_DATABASE", path)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(23));
        assert_eq!(store.read().unwrap(), original);
        assert_eq!(
            store
                .replace(1, 1, &json!({"id": "next"}))
                .unwrap()
                .revision,
            2
        );
    });
}

#[test]
fn interrupted_writer_child() {
    let Some(path) = std::env::var_os("NANIKA_STATE_TEST_DATABASE") else {
        return;
    };
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(
        "BEGIN IMMEDIATE; UPDATE extension_state SET revision=2, value='{\"id\":\"uncommitted\"}';"
    ).unwrap();
    // Exit without Rust destructors, so SQLite cannot roll back through Drop.
    std::process::exit(23);
}

#[test]
fn unversioned_state_upgrades_without_changing_content_or_revision() {
    _with_database(|path| {
        let db =
            nanika_database::open(path, include_str!("../src/extension-state-unversioned.sql"))
                .unwrap();
        db.execute(
            "INSERT INTO extension_state VALUES (1, 'com.nanika.chat', 7, ?1)",
            [r#"{"id":"original"}"#]
        )
        .unwrap();
        drop(db);
        let mut store = _open(path, "com.nanika.chat");
        let original = store.read().unwrap();
        assert_eq!(original.schema_version, 1);
        assert_eq!(original.revision, 7);
        assert_eq!(original.value, json!({"id":"original"}));
        let migrated = store.replace(7, 2, &json!({"renamed":"original"})).unwrap();
        assert_eq!(migrated.schema_version, 2);
        assert!(store.replace(8, 1, &json!({"id":"downgrade"})).is_err());
        assert_eq!(store.read().unwrap(), migrated);
        drop(store);
        assert_eq!(_open(path, "com.nanika.chat").read().unwrap(), migrated);
    });
}

#[test]
fn failed_legacy_upgrade_rolls_back_and_can_retry_after_repair() {
    _with_database(|path| {
        let db =
            nanika_database::open(path, include_str!("../src/extension-state-unversioned.sql"))
                .unwrap();
        db.execute_batch("PRAGMA ignore_check_constraints=ON; INSERT INTO extension_state VALUES (1,'com.nanika.chat',0,'{}');").unwrap();
        assert!(ExtensionStateStore::open(path, "com.nanika.chat", 1024).is_err());
        let columns: i64 = db.query_row("SELECT count(*) FROM pragma_table_info('extension_state') WHERE name='schema_version'", [], |row| row.get(0)).unwrap();
        assert_eq!(columns, 0);
        assert_eq!(
            db.query_row("SELECT revision FROM extension_state", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        db.execute_batch("UPDATE extension_state SET revision=1;")
            .unwrap();
        drop(db);
        let state = _open(path, "com.nanika.chat").read().unwrap();
        assert_eq!(state.revision, 1);
        assert_eq!(state.schema_version, 1);
    });
}

fn _open(path: &Path, extension: &str) -> ExtensionStateStore {
    ExtensionStateStore::open(path, extension, 1024).unwrap()
}

fn _with_database(test: impl FnOnce(&Path) + std::panic::UnwindSafe) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "nanika-state-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    let result = std::panic::catch_unwind(|| test(&root.join("state.db")));
    std::fs::remove_dir_all(root).unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}
