use super::{open, open_with_upgrade};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const SCHEMA: &str = "CREATE TABLE entries (id TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT; CREATE INDEX entries_value ON entries(value); PRAGMA user_version=1;";
const UPGRADED_SCHEMA: &str = "CREATE TABLE entries (id TEXT PRIMARY KEY, value TEXT NOT NULL, note TEXT NOT NULL DEFAULT '') STRICT; CREATE INDEX entries_value ON entries(value); PRAGMA user_version=2;";

#[test]
fn initializes_once_and_preserves_records() {
    let path = _path();
    let database = open(&path, SCHEMA).unwrap();
    database
        .execute("INSERT INTO entries VALUES ('saved', 'content')", [])
        .unwrap();
    drop(database);
    let database = open(&path, SCHEMA).unwrap();
    assert_eq!(
        database
            .query_row("SELECT value FROM entries", [], |row| row
                .get::<_, String>(0))
            .unwrap(),
        "content"
    );
    assert_eq!(
        database
            .query_row("PRAGMA foreign_keys", [], |row| row.get::<_, u32>(0))
            .unwrap(),
        1
    );
    drop(database);
    _cleanup(path);
}

#[test]
fn rejects_every_schema_object_change_without_rewriting_data() {
    for mutation in [
        "CREATE TABLE obsolete (value TEXT)",
        "CREATE TABLE sqliteXobsolete (value TEXT)",
        "ALTER TABLE entries ADD COLUMN obsolete TEXT",
        "DROP INDEX entries_value",
        "CREATE INDEX obsolete ON entries(id)",
        "CREATE TRIGGER obsolete AFTER INSERT ON entries BEGIN SELECT 1; END",
        "PRAGMA user_version=2"
    ] {
        let path = _path();
        let database = open(&path, SCHEMA).unwrap();
        database
            .execute("INSERT INTO entries VALUES ('saved', 'content')", [])
            .unwrap();
        database.execute_batch(mutation).unwrap();
        let before = super::_objects(&database).unwrap();
        assert!(
            open(&path, SCHEMA)
                .unwrap_err()
                .to_string()
                .contains("unsupported database schema")
        );
        assert_eq!(super::_objects(&database).unwrap(), before);
        assert_eq!(
            database
                .query_row("SELECT value FROM entries", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "content"
        );
        drop(database);
        _cleanup(path);
    }
}

#[test]
fn rejects_corruption_and_incomplete_schema_instead_of_repairing() {
    let path = _path();
    let database = Connection::open(&path).unwrap();
    database.execute_batch("CREATE TABLE entries (id TEXT, value TEXT); INSERT INTO entries VALUES ('saved', 'content');").unwrap();
    assert!(open(&path, SCHEMA).is_err());
    assert_eq!(
        database
            .query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
            .unwrap(),
        0
    );
    drop(database);
    _cleanup(path);
    let path = _path();
    std::fs::write(&path, b"invalid database").unwrap();
    assert!(open(&path, SCHEMA).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"invalid database");
    _cleanup(path);
}

#[test]
fn open_with_upgrade_re_verifies_and_rolls_back_mismatched_upgrades() {
    let path = _path();
    let database = open(&path, SCHEMA).unwrap();
    database
        .execute("INSERT INTO entries VALUES ('saved', 'content')", [])
        .unwrap();
    drop(database);

    // Declining an upgrade leaves existing data untouched.
    assert!(
        open_with_upgrade(&path, UPGRADED_SCHEMA, |_, version| {
            assert_eq!(version, 1);
            Ok(false)
        })
        .unwrap_err()
        .to_string()
        .contains("unsupported database schema")
    );

    // An upgrade that claims success without reaching the target schema is rolled back.
    assert!(
        open_with_upgrade(&path, UPGRADED_SCHEMA, |tx, _| {
            tx.execute_batch("PRAGMA user_version=2;")?;
            Ok(true)
        })
        .unwrap_err()
        .to_string()
        .contains("unsupported database schema")
    );
    let intact = open(&path, SCHEMA).unwrap();
    assert_eq!(
        intact
            .query_row("SELECT value FROM entries WHERE id = 'saved'", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap(),
        "content"
    );
    drop(intact);

    // A complete upgrade commits and reopens cleanly.
    let upgraded = open_with_upgrade(&path, UPGRADED_SCHEMA, |tx, version| {
        assert_eq!(version, 1);
        tx.execute_batch(
            "ALTER TABLE entries ADD COLUMN note TEXT NOT NULL DEFAULT ''; PRAGMA user_version=2;"
        )?;
        Ok(true)
    })
    .unwrap();
    assert_eq!(
        upgraded
            .query_row(
                "SELECT value, note FROM entries WHERE id = 'saved'",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            )
            .unwrap(),
        ("content".to_owned(), String::new())
    );
    drop(upgraded);
    _cleanup(path);
}

#[test]
fn readonly_mismatched_database_reports_unsupported_schema_without_write_lock() {
    let path = _path();
    let database = open(&path, SCHEMA).unwrap();
    database
        .execute("INSERT INTO entries VALUES ('saved', 'content')", [])
        .unwrap();
    drop(database);

    let original_permissions = std::fs::metadata(&path).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    std::fs::set_permissions(&path, readonly_permissions).unwrap();

    let error = open(&path, UPGRADED_SCHEMA).unwrap_err();
    assert!(
        error.to_string().contains("unsupported database schema"),
        "expected SQLITE_SCHEMA on read-only mismatched DB, got: {error}"
    );

    std::fs::set_permissions(&path, original_permissions).unwrap();
    _cleanup(path);
}

#[test]
fn concurrent_first_openers_initialize_once_without_error() {
    let path = _path();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let workers = (0..4)
        .map(|_| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                let conn = open(&path, SCHEMA).unwrap();
                conn.query_row("SELECT count(*) FROM entries", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap()
            })
        })
        .collect::<Vec<_>>();
    for worker in workers {
        assert_eq!(worker.join().unwrap(), 0);
    }
    _cleanup(path);
}

fn _path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "nanika-database-{}-{}.db",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn _cleanup(path: PathBuf) {
    for file in [
        path.clone(),
        path.with_extension("db-wal"),
        path.with_extension("db-shm")
    ] {
        if file.exists() {
            std::fs::remove_file(file).unwrap();
        }
    }
}
