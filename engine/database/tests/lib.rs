use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use super::{
    DatabaseStatus, Migration, MigrationReport, application_id, inspect, migrate, open,
    open_or_reset_cache
};

const APP_ID: u32 = application_id(*b"NANT");

const SCHEMA_V1: &str = "
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL
) STRICT;
PRAGMA user_version=1;
";

const SCHEMA_V2: &str = "
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
) STRICT;
PRAGMA user_version=2;
";

const SCHEMA_V3: &str = "
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX idx_items_pinned ON items(pinned);
PRAGMA user_version=3;
";

const MIGRATIONS_V1_TO_V3: &[Migration] = &[
    Migration {
        from: 1,
        to: 2,
        up: |tx| tx.execute_batch("ALTER TABLE items ADD COLUMN note TEXT NOT NULL DEFAULT '';")
    },
    Migration {
        from: 2,
        to: 3,
        up: |tx| {
            tx.execute_batch(
                "ALTER TABLE items ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
                 CREATE INDEX idx_items_pinned ON items(pinned);"
            )
        }
    }
];

struct _TempDir(PathBuf);

impl _TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be valid")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "nanika-database-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("temp directory should be created");
        Self(path)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for _TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn open_sets_application_id_version_pragmas_and_permissions() {
    let dir = _TempDir::new("init");
    let db_path = dir.path().join("nested").join("test.db");

    let conn = open(&db_path, APP_ID, SCHEMA_V1).expect("open should initialize");
    let app_id: i64 = conn
        .query_row("PRAGMA application_id;", [], |row| row.get(0))
        .expect("application_id should read");
    let version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("user_version should read");
    let trusted_schema: i64 = conn
        .query_row("PRAGMA trusted_schema;", [], |row| row.get(0))
        .expect("trusted_schema should read");
    assert_eq!(app_id, i64::from(APP_ID));
    assert_eq!(version, 1);
    assert_eq!(trusted_schema, 0);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mode = fs::metadata(&db_path)
            .expect("db metadata should exist")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn open_rejects_application_id_mismatch_and_structural_drift() {
    let dir = _TempDir::new("mismatch");
    let db_path = dir.path().join("test.db");

    open(&db_path, APP_ID, SCHEMA_V1).expect("initial open should succeed");

    let wrong_app = open(&db_path, application_id(*b"OTHR"), SCHEMA_V1);
    assert!(wrong_app.is_err());

    let mismatched_schema = "
        CREATE TABLE items (id INTEGER PRIMARY KEY, different TEXT NOT NULL) STRICT;
        PRAGMA user_version=1;
    ";
    assert!(open(&db_path, APP_ID, mismatched_schema).is_err());
}

#[test]
fn open_rejects_downgrade_from_newer_user_version() {
    let dir = _TempDir::new("downgrade");
    let db_path = dir.path().join("test.db");

    open(&db_path, APP_ID, SCHEMA_V2).expect("v2 open should initialize");
    assert!(open(&db_path, APP_ID, SCHEMA_V1).is_err());
}

#[test]
fn inspect_reports_lifecycle_states_without_mutating_or_creating_files() {
    let dir = _TempDir::new("inspect");
    let missing_path = dir.path().join("never-created").join("test.db");
    assert_eq!(
        inspect(&missing_path, APP_ID, SCHEMA_V1).expect("inspect on missing path should succeed"),
        DatabaseStatus::Uninitialized
    );
    assert!(!missing_path.exists());
    assert!(!missing_path.parent().expect("parent").exists());

    assert_eq!(
        inspect(":memory:", APP_ID, SCHEMA_V1).expect("inspect on :memory: should succeed"),
        DatabaseStatus::Uninitialized
    );

    let db_path = dir.path().join("test.db");
    let conn = open(&db_path, APP_ID, SCHEMA_V1).expect("v1 open should succeed");
    assert_eq!(
        inspect(&db_path, APP_ID, SCHEMA_V1).expect("inspect while WAL open should succeed"),
        DatabaseStatus::Current { version: 1 }
    );
    drop(conn);
    assert_eq!(
        inspect(&db_path, APP_ID, SCHEMA_V1).expect("inspect after close should succeed"),
        DatabaseStatus::Current { version: 1 }
    );

    // Inspecting against newer schema reports UpgradeRequired without mutating or creating .bak.
    assert_eq!(
        inspect(&db_path, APP_ID, SCHEMA_V3).expect("inspect v1 against v3 should succeed"),
        DatabaseStatus::UpgradeRequired {
            current_version: 1,
            target_version: 3
        }
    );
    assert!(open(&db_path, APP_ID, SCHEMA_V3).is_err());
    assert!(!dir.path().join("test.db.v1.bak").exists());
    let raw = Connection::open(&db_path).unwrap();
    let version: i64 = raw
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 1);
    drop(raw);

    // Inspecting newer DB with older target schema reports UnsupportedNewer.
    let v2_path = dir.path().join("v2.db");
    open(&v2_path, APP_ID, SCHEMA_V2).unwrap();
    assert_eq!(
        inspect(&v2_path, APP_ID, SCHEMA_V1).expect("inspect v2 against v1 should succeed"),
        DatabaseStatus::UnsupportedNewer {
            current_version: 2,
            target_version: 1
        }
    );

    // Corrupt bytes, wrong application_id, and drifted schema all report Incompatible.
    let corrupt_path = dir.path().join("corrupt.db");
    fs::write(&corrupt_path, b"not a valid sqlite file").unwrap();
    assert_eq!(
        inspect(&corrupt_path, APP_ID, SCHEMA_V1).unwrap(),
        DatabaseStatus::Incompatible
    );
    assert_eq!(
        inspect(&db_path, application_id(*b"OTHR"), SCHEMA_V1).unwrap(),
        DatabaseStatus::Incompatible
    );
    let drifted = "
        CREATE TABLE items (id INTEGER PRIMARY KEY, other TEXT NOT NULL) STRICT;
        PRAGMA user_version=1;
    ";
    assert_eq!(
        inspect(&db_path, APP_ID, drifted).unwrap(),
        DatabaseStatus::Incompatible
    );
}

#[test]
fn migrate_upgrades_sequentially_snapshots_rolls_back_on_failure_and_is_idempotent() {
    let dir = _TempDir::new("migrate");
    let missing_path = dir.path().join("missing.db");
    assert!(migrate(&missing_path, APP_ID, SCHEMA_V3, MIGRATIONS_V1_TO_V3).is_err());
    assert!(!missing_path.exists());
    assert!(migrate(":memory:", APP_ID, SCHEMA_V3, MIGRATIONS_V1_TO_V3).is_err());

    let db_path = dir.path().join("test.db");
    {
        let conn = open(&db_path, APP_ID, SCHEMA_V1).expect("v1 open should succeed");
        conn.execute("INSERT INTO items (id, name) VALUES (1, 'alpha');", [])
            .expect("seed insert should succeed");
    }

    let failing_migrations = &[
        Migration {
            from: 1,
            to: 2,
            up: |tx| {
                tx.execute_batch("ALTER TABLE items ADD COLUMN note TEXT NOT NULL DEFAULT '';")
            }
        },
        Migration {
            from: 2,
            to: 3,
            up: |tx| tx.execute_batch("SELECT * FROM missing_table;")
        }
    ];
    assert!(migrate(&db_path, APP_ID, SCHEMA_V3, failing_migrations).is_err());

    // Failed multi-step migration rolls back completely to v1 while keeping data intact.
    assert_eq!(
        inspect(&db_path, APP_ID, SCHEMA_V3).unwrap(),
        DatabaseStatus::UpgradeRequired {
            current_version: 1,
            target_version: 3
        }
    );
    {
        let conn = Connection::open(&db_path).expect("raw open should succeed");
        let version: i64 = conn
            .query_row("PRAGMA user_version;", [], |row| row.get(0))
            .expect("user_version should read");
        let name: String = conn
            .query_row("SELECT name FROM items WHERE id = 1;", [], |row| row.get(0))
            .expect("seed row should remain");
        assert_eq!(version, 1);
        assert_eq!(name, "alpha");
    }

    // Valid sequential v1 -> v2 -> v3 upgrade succeeds, preserves rows, and writes v1 backup.
    let report = migrate(&db_path, APP_ID, SCHEMA_V3, MIGRATIONS_V1_TO_V3)
        .expect("v1->v3 migration should succeed");
    let backup_path = dir.path().join("test.db.v1.bak");
    assert_eq!(
        report,
        MigrationReport {
            from_version: 1,
            to_version: 3,
            backup_path: Some(backup_path.clone())
        }
    );
    assert_eq!(
        inspect(&db_path, APP_ID, SCHEMA_V3).unwrap(),
        DatabaseStatus::Current { version: 3 }
    );

    let conn = open(&db_path, APP_ID, SCHEMA_V3).expect("v3 open after migration should succeed");
    let version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("user_version should be 3");
    let row: (String, String, i64) = conn
        .query_row(
            "SELECT name, note, pinned FROM items WHERE id = 1;",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        )
        .expect("migrated row should query cleanly");
    assert_eq!(version, 3);
    assert_eq!(row, ("alpha".to_owned(), String::new(), 0));
    drop(conn);

    // Repeating migrate at current version is an idempotent no-op without writing another backup.
    assert_eq!(
        migrate(&db_path, APP_ID, SCHEMA_V3, MIGRATIONS_V1_TO_V3).unwrap(),
        MigrationReport {
            from_version: 3,
            to_version: 3,
            backup_path: None
        }
    );

    assert!(backup_path.is_file());
    let backup = Connection::open(&backup_path).expect("backup should open cleanly");
    let backup_version: i64 = backup
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("backup version should be 1");
    assert_eq!(backup_version, 1);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mode = fs::metadata(&backup_path)
            .expect("backup metadata should exist")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn migrate_supports_table_rebuild_and_preserves_existing_backup() {
    let dir = _TempDir::new("rebuild-and-preserve");
    let db_path = dir.path().join("test.db");

    {
        let conn = open(&db_path, APP_ID, SCHEMA_V1).unwrap();
        conn.execute("INSERT INTO items (id, name) VALUES (7, 'rebuilt');", [])
            .unwrap();
    }
    let backup_path = dir.path().join("test.db.v1.bak");
    fs::write(&backup_path, b"sentinel-v1-backup").unwrap();

    let rebuild_schema_v2 = "
        CREATE TABLE items (
            id INTEGER PRIMARY KEY,
            label TEXT NOT NULL CHECK (label <> ''),
            UNIQUE (label)
        ) STRICT;
        PRAGMA user_version=2;
    ";
    let rebuild_migrations = &[Migration {
        from: 1,
        to: 2,
        up: |tx| {
            tx.execute_batch(
                "CREATE TABLE items_new (
                    id INTEGER PRIMARY KEY,
                    label TEXT NOT NULL CHECK (label <> ''),
                    UNIQUE (label)
                ) STRICT;
                INSERT INTO items_new (id, label) SELECT id, name FROM items;
                DROP TABLE items;
                ALTER TABLE items_new RENAME TO items;"
            )
        }
    }];

    let report = migrate(&db_path, APP_ID, rebuild_schema_v2, rebuild_migrations)
        .expect("table-rebuild migration should succeed");
    assert_eq!(
        report,
        MigrationReport {
            from_version: 1,
            to_version: 2,
            backup_path: Some(backup_path.clone())
        }
    );
    assert_eq!(fs::read(&backup_path).unwrap(), b"sentinel-v1-backup");

    let conn = open(&db_path, APP_ID, rebuild_schema_v2).expect("rebuilt v2 should open");
    let label: String = conn
        .query_row("SELECT label FROM items WHERE id = 7;", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(label, "rebuilt");
}

#[test]
fn open_or_reset_cache_rebuilds_corrupt_or_mismatched_databases() {
    let dir = _TempDir::new("cache-reset");
    let db_path = dir.path().join("cache.db");

    fs::write(&db_path, b"not a valid sqlite file").expect("corrupt bytes should write");
    let conn = open_or_reset_cache(&db_path, APP_ID, SCHEMA_V1)
        .expect("corrupt cache database should reset cleanly");
    conn.execute("INSERT INTO items (id, name) VALUES (1, 'fresh');", [])
        .expect("rebuilt cache should be writable");
    drop(conn);

    // Mismatched application_id resets instead of failing.
    let conn = open_or_reset_cache(&db_path, application_id(*b"NAN2"), SCHEMA_V1)
        .expect("mismatched cache database should reset cleanly");
    let count: i64 = conn
        .query_row("SELECT count(*) FROM items;", [], |row| row.get(0))
        .expect("count should query");
    assert_eq!(count, 0);
    drop(conn);

    // Older cache schema resets cleanly to v2 without writing a pre-upgrade snapshot.
    let conn = open_or_reset_cache(&db_path, application_id(*b"NAN2"), SCHEMA_V2)
        .expect("older cache schema version should reset cleanly");
    let version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("version should read");
    assert_eq!(version, 2);
    assert!(!dir.path().join("cache.db.v1.bak").exists());
}

#[test]
fn read_only_mismatched_database_returns_error() {
    let dir = _TempDir::new("readonly");
    let db_path = dir.path().join("readonly.db");
    fs::write(&db_path, b"corrupt").expect("seed bytes should write");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(&db_path, fs::Permissions::from_mode(0o444))
            .expect("readonly mode should apply");
    }

    assert!(open(&db_path, APP_ID, SCHEMA_V1).is_err());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let _ = fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600));
    }
}

#[test]
fn concurrent_first_openers_succeed() {
    let dir = _TempDir::new("concurrent");
    let db_path = Arc::new(dir.path().join("shared.db"));
    let barrier = Arc::new(Barrier::new(4));

    let handles: Vec<_> = (0..4)
        .map(|_| {
            let db_path = Arc::clone(&db_path);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                let conn = open(&*db_path, APP_ID, SCHEMA_V1).expect("concurrent open should pass");
                let count: i64 = conn
                    .query_row("SELECT count(*) FROM items;", [], |row| row.get(0))
                    .expect("query should work");
                assert_eq!(count, 0);
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("thread should not panic");
    }
}

#[test]
fn in_memory_database_opens_and_queries_cleanly() {
    let conn = open(":memory:", APP_ID, SCHEMA_V1).expect("in-memory open should pass");
    conn.execute("INSERT INTO items (id, name) VALUES (1, 'mem');", [])
        .expect("insert should pass");
    let name: String = conn
        .query_row("SELECT name FROM items WHERE id = 1;", [], |row| row.get(0))
        .expect("query should pass");
    assert_eq!(name, "mem");
}

#[test]
fn open_and_inspect_reject_strict_default_check_unique_index_fk_and_sqlitex_drift() {
    let dir = _TempDir::new("drift-details");

    // 1. Missing STRICT modifier on table.
    let no_strict = dir.path().join("no-strict.db");
    {
        let raw = Connection::open(&no_strict).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
             PRAGMA user_version = 1;"
        ))
        .unwrap();
    }
    assert!(open(&no_strict, APP_ID, SCHEMA_V1).is_err());
    assert_eq!(
        inspect(&no_strict, APP_ID, SCHEMA_V1).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 2. Differing DEFAULT value on column.
    let bad_default = dir.path().join("bad-default.db");
    open(&bad_default, APP_ID, SCHEMA_V2).unwrap();
    let changed_default_schema = "
        CREATE TABLE items (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            note TEXT NOT NULL DEFAULT 'different'
        ) STRICT;
        PRAGMA user_version=2;
    ";
    assert!(open(&bad_default, APP_ID, changed_default_schema).is_err());
    assert_eq!(
        inspect(&bad_default, APP_ID, changed_default_schema).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 3. Missing CHECK constraint on table.
    let check_expected = "
        CREATE TABLE items (
            id INTEGER PRIMARY KEY,
            name TEXT NOT NULL CHECK (name <> '')
        ) STRICT;
        PRAGMA user_version=1;
    ";
    let missing_check = dir.path().join("missing-check.db");
    open(&missing_check, APP_ID, SCHEMA_V1).unwrap();
    assert!(open(&missing_check, APP_ID, check_expected).is_err());
    assert_eq!(
        inspect(&missing_check, APP_ID, check_expected).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 4. Missing UNIQUE constraint on table column.
    let unique_expected = "
        CREATE TABLE items (
            id INTEGER PRIMARY KEY,
            code TEXT NOT NULL UNIQUE
        ) STRICT;
        PRAGMA user_version=1;
    ";
    let missing_unique = dir.path().join("missing-unique.db");
    {
        let raw = Connection::open(&missing_unique).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE items (id INTEGER PRIMARY KEY, code TEXT NOT NULL) STRICT;
             PRAGMA user_version = 1;"
        ))
        .unwrap();
    }
    assert!(open(&missing_unique, APP_ID, unique_expected).is_err());
    assert_eq!(
        inspect(&missing_unique, APP_ID, unique_expected).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 5. Index definition drift on same (type, name, tbl_name).
    let bad_index = dir.path().join("bad-index.db");
    {
        let raw = Connection::open(&bad_index).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE items (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 note TEXT NOT NULL DEFAULT '',
                 pinned INTEGER NOT NULL DEFAULT 0
             ) STRICT;
             CREATE INDEX idx_items_pinned ON items(name);
             PRAGMA user_version = 3;"
        ))
        .unwrap();
    }
    assert!(open(&bad_index, APP_ID, SCHEMA_V3).is_err());
    assert_eq!(
        inspect(&bad_index, APP_ID, SCHEMA_V3).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 6. Extra `sqliteX*` object must not be hidden by wildcard filtering.
    let sqlitex = dir.path().join("sqlitex.db");
    {
        let raw = Connection::open(&sqlitex).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL) STRICT;
             CREATE TABLE sqliteXextra (x INTEGER) STRICT;
             PRAGMA user_version = 1;"
        ))
        .unwrap();
    }
    assert!(open(&sqlitex, APP_ID, SCHEMA_V1).is_err());
    assert_eq!(
        inspect(&sqlitex, APP_ID, SCHEMA_V1).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 7. Missing FOREIGN KEY constraint on child table.
    let fk_expected = "
        CREATE TABLE parents (id INTEGER PRIMARY KEY) STRICT;
        CREATE TABLE children (
            id INTEGER PRIMARY KEY,
            parent_id INTEGER NOT NULL REFERENCES parents(id) ON DELETE CASCADE
        ) STRICT;
        PRAGMA user_version=1;
    ";
    let fk_missing = dir.path().join("missing-fk.db");
    {
        let raw = Connection::open(&fk_missing).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE parents (id INTEGER PRIMARY KEY) STRICT;
             CREATE TABLE children (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL) STRICT;
             PRAGMA user_version = 1;"
        ))
        .unwrap();
    }
    assert!(open(&fk_missing, APP_ID, fk_expected).is_err());
    assert_eq!(
        inspect(&fk_missing, APP_ID, fk_expected).unwrap(),
        DatabaseStatus::Incompatible
    );

    // 8. Split composite FOREIGN KEY must not match single composite FOREIGN KEY.
    let composite_fk_expected = "
        CREATE TABLE parents (
            a INTEGER NOT NULL,
            b INTEGER NOT NULL,
            PRIMARY KEY (a, b)
        ) STRICT;
        CREATE TABLE children (
            id INTEGER PRIMARY KEY,
            a INTEGER NOT NULL,
            b INTEGER NOT NULL,
            FOREIGN KEY (a, b) REFERENCES parents(a, b)
        ) STRICT;
        PRAGMA user_version=1;
    ";
    let split_fk = dir.path().join("split-fk.db");
    {
        let raw = Connection::open(&split_fk).unwrap();
        raw.execute_batch(&format!(
            "PRAGMA application_id = {APP_ID};
             CREATE TABLE parents (
                 a INTEGER NOT NULL,
                 b INTEGER NOT NULL,
                 PRIMARY KEY (a, b)
             ) STRICT;
             CREATE TABLE children (
                 id INTEGER PRIMARY KEY,
                 a INTEGER NOT NULL REFERENCES parents(a),
                 b INTEGER NOT NULL REFERENCES parents(b)
             ) STRICT;
             PRAGMA user_version = 1;"
        ))
        .unwrap();
    }
    assert!(open(&split_fk, APP_ID, composite_fk_expected).is_err());
    assert_eq!(
        inspect(&split_fk, APP_ID, composite_fk_expected).unwrap(),
        DatabaseStatus::Incompatible
    );
}

#[test]
fn migrate_rebuilds_parent_table_preserving_cascade_children_and_rejects_fk_violations() {
    let dir = _TempDir::new("fk-rebuild");

    let schema_v1 = "
        CREATE TABLE parents (id INTEGER PRIMARY KEY) STRICT;
        CREATE TABLE children (
            id INTEGER PRIMARY KEY,
            parent_id INTEGER NOT NULL REFERENCES parents(id) ON DELETE CASCADE
        ) STRICT;
        PRAGMA user_version=1;
    ";
    let schema_v2 = "
        CREATE TABLE parents (
            id INTEGER PRIMARY KEY,
            label TEXT NOT NULL DEFAULT ''
        ) STRICT;
        CREATE TABLE children (
            id INTEGER PRIMARY KEY,
            parent_id INTEGER NOT NULL REFERENCES parents(id) ON DELETE CASCADE
        ) STRICT;
        PRAGMA user_version=2;
    ";

    // Part 1: Rebuilding a parent table preserves ON DELETE CASCADE children.
    let db_rebuild = dir.path().join("rebuild.db");
    {
        let conn = open(&db_rebuild, APP_ID, schema_v1).unwrap();
        conn.execute("INSERT INTO parents (id) VALUES (1);", [])
            .unwrap();
        conn.execute("INSERT INTO children (id, parent_id) VALUES (10, 1);", [])
            .unwrap();
    }
    let rebuild_migrations = &[Migration {
        from: 1,
        to: 2,
        up: |tx| {
            tx.execute_batch(
                "CREATE TABLE parents_new (
                    id INTEGER PRIMARY KEY,
                    label TEXT NOT NULL DEFAULT ''
                ) STRICT;
                INSERT INTO parents_new (id, label) SELECT id, '' FROM parents;
                DROP TABLE parents;
                ALTER TABLE parents_new RENAME TO parents;"
            )
        }
    }];
    migrate(&db_rebuild, APP_ID, schema_v2, rebuild_migrations)
        .expect("parent rebuild migration should preserve children");
    let conn = open(&db_rebuild, APP_ID, schema_v2).unwrap();
    let child_parent: i64 = conn
        .query_row("SELECT parent_id FROM children WHERE id = 10;", [], |row| {
            row.get(0)
        })
        .expect("child row must survive parent rebuild");
    assert_eq!(child_parent, 1);
    drop(conn);

    // Part 2: Migration leaving an orphan FK row fails PRAGMA foreign_key_check and rolls back.
    let db_orphan = dir.path().join("orphan.db");
    {
        let conn = open(&db_orphan, APP_ID, schema_v1).unwrap();
        conn.execute("INSERT INTO parents (id) VALUES (1);", [])
            .unwrap();
        conn.execute("INSERT INTO children (id, parent_id) VALUES (10, 1);", [])
            .unwrap();
    }
    let corrupting_migrations = &[Migration {
        from: 1,
        to: 2,
        up: |tx| {
            tx.execute_batch(
                "ALTER TABLE parents ADD COLUMN label TEXT NOT NULL DEFAULT '';
                 DELETE FROM parents WHERE id = 1;"
            )
        }
    }];
    assert!(migrate(&db_orphan, APP_ID, schema_v2, corrupting_migrations).is_err());

    let conn = open(&db_orphan, APP_ID, schema_v1).expect("failed migration must roll back to v1");
    let parent_exists: i64 = conn
        .query_row("SELECT count(*) FROM parents WHERE id = 1;", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(parent_exists, 1);
}
