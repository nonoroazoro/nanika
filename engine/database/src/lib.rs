#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::ffi::ErrorCode;
use rusqlite::{Connection, Error, OpenFlags, OptionalExtension, Result};

#[path = "DatabaseStatus.rs"]
mod database_status;
pub use database_status::DatabaseStatus;
#[path = "Migration.rs"]
mod migration;
pub use migration::Migration;
#[path = "MigrationReport.rs"]
mod migration_report;
pub use migration_report::MigrationReport;

const BUSY_TIMEOUT_MS: u32 = 5_000;
static BACKUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct _SchemaObject {
    kind: String,
    name: String,
    table_name: String,
    normalized_sql: Option<String>
}

struct _ExpectedSchema {
    version: u32,
    objects: Vec<_SchemaObject>
}

struct _DatabaseHeader {
    application_id: i64,
    user_version: i64,
    object_count: i64
}

enum _OpenFailure {
    Resettable(Error),
    Fatal(Error)
}

/// Converts a 4-byte ASCII tag (`tag[0] < 0x80`) into a positive SQLite `PRAGMA application_id`.
pub const fn application_id(tag: [u8; 4]) -> u32 {
    let id = u32::from_be_bytes(tag);
    assert!(
        id > 0 && id <= i32::MAX as u32,
        "application_id must be a positive 31-bit value"
    );
    id
}

/// Inspects a database read-only against `(application_id, schema)` without mutating or creating files.
pub fn inspect(
    path: impl AsRef<Path>,
    application_id: u32,
    schema: &str
) -> Result<DatabaseStatus> {
    _validate_application_id(application_id)?;
    let expected = _inspect_expected_schema(schema)?;
    let path = path.as_ref();
    if _is_in_memory(path) || !path.try_exists().map_err(_io_error)? {
        return Ok(DatabaseStatus::Uninitialized);
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = match Connection::open_with_flags(path, flags) {
        Ok(connection) => connection,
        Err(error) => return _inspect_error(error)
    };
    if let Err(error) = _configure_connection(&connection) {
        return _inspect_error(error);
    }
    let header = match _read_header(&connection) {
        Ok(header) => header,
        Err(error) => return _inspect_error(error)
    };

    if header.user_version == 0 && header.application_id == 0 && header.object_count == 0 {
        return Ok(DatabaseStatus::Uninitialized);
    }
    if header.application_id != i64::from(application_id) {
        return Ok(DatabaseStatus::Incompatible);
    }
    let Some(current_version) = u32::try_from(header.user_version)
        .ok()
        .filter(|version| *version >= 1)
    else {
        return Ok(DatabaseStatus::Incompatible);
    };
    if current_version > expected.version {
        return Ok(DatabaseStatus::UnsupportedNewer {
            current_version,
            target_version: expected.version
        });
    }
    if current_version < expected.version {
        return Ok(DatabaseStatus::UpgradeRequired {
            current_version,
            target_version: expected.version
        });
    }
    match _matches_schema(&connection, &expected) {
        Ok(true) => Ok(DatabaseStatus::Current {
            version: current_version
        }),
        Ok(false) => Ok(DatabaseStatus::Incompatible),
        Err(error) => _inspect_error(error)
    }
}

/// Opens a SQLite database with strict `application_id`, `user_version`, and schema admission.
pub fn open(path: impl AsRef<Path>, application_id: u32, schema: &str) -> Result<Connection> {
    _open_internal(path.as_ref(), application_id, schema).map_err(|failure| match failure {
        _OpenFailure::Resettable(error) | _OpenFailure::Fatal(error) => error
    })
}

/// Opens a rebuildable SQLite cache, resetting incompatible or corrupt files automatically.
pub fn open_or_reset_cache(
    path: impl AsRef<Path>,
    application_id: u32,
    schema: &str
) -> Result<Connection> {
    let path = path.as_ref();
    match _open_internal(path, application_id, schema) {
        Ok(connection) => Ok(connection),
        Err(_OpenFailure::Resettable(_)) => {
            if !_is_in_memory(path) {
                _remove_database_files(path)?;
            }
            _open_internal(path, application_id, schema).map_err(|failure| match failure {
                _OpenFailure::Resettable(error) | _OpenFailure::Fatal(error) => error
            })
        }
        Err(_OpenFailure::Fatal(error)) => Err(error)
    }
}

/// Snapshots and explicitly migrates an existing database to `schema` after user confirmation.
pub fn migrate(
    path: impl AsRef<Path>,
    application_id: u32,
    schema: &str,
    migrations: &[Migration]
) -> Result<MigrationReport> {
    let path = path.as_ref();
    if _is_in_memory(path) {
        return Err(_validation_error(
            "cannot migrate an in-memory database".to_owned()
        ));
    }
    _validate_application_id(application_id)?;
    let expected = _inspect_expected_schema(schema)?;
    _validate_migrations(migrations, expected.version)?;

    if !path.try_exists().map_err(_io_error)? {
        return Err(_validation_error(
            "cannot migrate a database that does not exist".to_owned()
        ));
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(path, flags)?;
    _configure_connection(&connection)?;

    let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let header = _read_header(&tx)?;
    if header.user_version == 0 && header.application_id == 0 && header.object_count == 0 {
        return Err(_validation_error(
            "cannot migrate an uninitialized database".to_owned()
        ));
    }
    if header.application_id != i64::from(application_id) {
        return Err(_validation_error(format!(
            "database application_id mismatch: expected {application_id}, found {}",
            header.application_id
        )));
    }
    let current_version = _parse_schema_version(header.user_version)?;
    if current_version > expected.version {
        return Err(_validation_error(format!(
            "database schema version {current_version} is newer than supported version {}",
            expected.version
        )));
    }
    if current_version == expected.version {
        if !_matches_schema(&tx, &expected)? {
            return Err(_validation_error(
                "database schema does not match expected target schema".to_owned()
            ));
        }
        tx.commit()?;
        return Ok(MigrationReport {
            from_version: current_version,
            to_version: current_version,
            backup_path: None
        });
    }

    for version in current_version..expected.version {
        if !migrations
            .iter()
            .any(|candidate| candidate.from == version && candidate.to == version + 1)
        {
            return Err(_validation_error(format!(
                "missing database migration step {version} -> {}",
                version + 1
            )));
        }
    }

    // Release the transaction before VACUUM INTO because SQLite forbids VACUUM inside a tx.
    drop(tx);
    let backup_path = _backup_before_upgrade(&connection, path, current_version)?;

    // Disable foreign_keys outside the migration transaction so parent-table rebuilds do not
    // trigger ON DELETE CASCADE; integrity is verified via PRAGMA foreign_key_check before commit.
    connection.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let rechecked = _read_header(&tx)?;
    if rechecked.application_id != i64::from(application_id) {
        return Err(_validation_error(format!(
            "database application_id changed concurrently to {}",
            rechecked.application_id
        )));
    }
    let rechecked_version = _parse_schema_version(rechecked.user_version)?;
    if rechecked_version == expected.version {
        if !_matches_schema(&tx, &expected)? {
            return Err(_validation_error(
                "database schema does not match expected target schema".to_owned()
            ));
        }
        tx.commit()?;
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        _enable_wal_mode(&connection)?;
        _restrict_database_permissions(path)?;
        return Ok(MigrationReport {
            from_version: current_version,
            to_version: expected.version,
            backup_path: backup_path
                .try_exists()
                .unwrap_or(false)
                .then_some(backup_path)
        });
    }
    if rechecked_version != current_version {
        return Err(_validation_error(format!(
            "database schema version changed concurrently from {current_version} to {rechecked_version} during migration"
        )));
    }

    for version in rechecked_version..expected.version {
        let step = migrations
            .iter()
            .find(|candidate| candidate.from == version && candidate.to == version + 1)
            .ok_or_else(|| {
                _validation_error(format!(
                    "missing database migration step {version} -> {}",
                    version + 1
                ))
            })?;
        (step.up)(&tx)?;
        tx.pragma_update(None, "user_version", step.to)?;
    }

    _verify_schema(&tx, application_id, &expected)?;
    let violation: Option<(String, Option<i64>, String, Option<i64>)> = tx
        .query_row("PRAGMA foreign_key_check;", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .optional()?;
    if let Some((table, _, parent, _)) = violation {
        return Err(_validation_error(format!(
            "database migration violated foreign key constraint from {table} to {parent}"
        )));
    }
    tx.commit()?;
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;

    _enable_wal_mode(&connection)?;
    _restrict_database_permissions(path)?;
    Ok(MigrationReport {
        from_version: current_version,
        to_version: expected.version,
        backup_path: Some(backup_path)
    })
}

fn _open_internal(
    path: &Path,
    application_id: u32,
    schema: &str
) -> std::result::Result<Connection, _OpenFailure> {
    _validate_application_id(application_id).map_err(_OpenFailure::Fatal)?;
    let expected = _inspect_expected_schema(schema).map_err(_OpenFailure::Fatal)?;

    let in_memory = _is_in_memory(path);
    if !in_memory
        && let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| _OpenFailure::Fatal(_io_error(error)))?;
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = Connection::open_with_flags(path, flags).map_err(_classify_open_error)?;
    _configure_connection(&connection).map_err(_classify_open_error)?;

    _admit_current(&mut connection, application_id, schema, &expected)?;

    if !in_memory {
        _enable_wal_mode(&connection).map_err(_classify_open_error)?;
        _restrict_database_permissions(path).map_err(_OpenFailure::Fatal)?;
    }
    Ok(connection)
}

fn _admit_current(
    connection: &mut Connection,
    application_id: u32,
    schema: &str,
    expected: &_ExpectedSchema
) -> std::result::Result<(), _OpenFailure> {
    let target_version = expected.version;
    let tx = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(_classify_open_error)?;
    let header = _read_header(&tx).map_err(_classify_open_error)?;

    if header.user_version == 0 && header.application_id == 0 && header.object_count == 0 {
        tx.execute_batch(&format!("PRAGMA application_id = {application_id};"))
            .map_err(_OpenFailure::Fatal)?;
        tx.execute_batch(schema).map_err(_OpenFailure::Fatal)?;
        _verify_schema(&tx, application_id, expected).map_err(_OpenFailure::Fatal)?;
        tx.commit().map_err(_OpenFailure::Fatal)?;
        return Ok(());
    }

    if header.application_id != i64::from(application_id) {
        return Err(_OpenFailure::Resettable(_validation_error(format!(
            "database application_id mismatch: expected {application_id}, found {}",
            header.application_id
        ))));
    }

    let current_version =
        _parse_schema_version(header.user_version).map_err(_OpenFailure::Resettable)?;
    if current_version > target_version {
        return Err(_OpenFailure::Resettable(_validation_error(format!(
            "database schema version {current_version} is newer than supported version {target_version}"
        ))));
    }
    if current_version < target_version {
        return Err(_OpenFailure::Resettable(_validation_error(format!(
            "database schema version {current_version} requires migration to version {target_version}"
        ))));
    }

    if !_matches_schema(&tx, expected).map_err(_classify_open_error)? {
        return Err(_OpenFailure::Resettable(_validation_error(
            "database schema does not match expected target schema".to_owned()
        )));
    }
    tx.commit().map_err(_OpenFailure::Fatal)?;
    Ok(())
}

fn _backup_before_upgrade(connection: &Connection, path: &Path, version: u32) -> Result<PathBuf> {
    let backup_path = _backup_path(path, version);
    if backup_path.try_exists().map_err(_io_error)? {
        return Ok(backup_path);
    }
    let seq = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!(
        "{}.tmp-{}-{seq}",
        backup_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("backup"),
        std::process::id()
    );
    let temp_path = backup_path.with_file_name(temp_name);
    let _ = std::fs::remove_file(&temp_path);

    let temp_str = temp_path
        .to_str()
        .ok_or_else(|| Error::InvalidPath(temp_path.clone()))?;
    if let Err(error) = connection.execute("VACUUM INTO ?1;", [temp_str]) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(error);
    }
    if let Err(error) = _restrict_file_permissions(&temp_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(error);
    }
    match _verify_snapshot_version(&temp_path, version) {
        Ok(true) => {}
        Ok(false) => {
            let _ = std::fs::remove_file(&temp_path);
            return Ok(backup_path);
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(error);
        }
    }

    match std::fs::hard_link(&temp_path, &backup_path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&temp_path);
            Ok(backup_path)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&temp_path);
            Ok(backup_path)
        }
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
            if !backup_path.try_exists().map_err(_io_error)? {
                if let Err(rename_error) = std::fs::rename(&temp_path, &backup_path) {
                    let _ = std::fs::remove_file(&temp_path);
                    return Err(_io_error(rename_error));
                }
            } else {
                let _ = std::fs::remove_file(&temp_path);
            }
            Ok(backup_path)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(_io_error(error))
        }
    }
}

fn _verify_snapshot_version(snapshot_path: &Path, expected_version: u32) -> Result<bool> {
    let snapshot = Connection::open_with_flags(
        snapshot_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
    )?;
    let snapshot_version: i64 = snapshot.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    Ok(snapshot_version == i64::from(expected_version))
}

fn _backup_path(path: &Path, version: u32) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("database");
    path.with_file_name(format!("{file_name}.v{version}.bak"))
}

fn _inspect_expected_schema(schema: &str) -> Result<_ExpectedSchema> {
    let expected = Connection::open_in_memory()?;
    _configure_connection(&expected)?;
    expected.execute_batch(schema)?;
    let raw_version: i64 = expected.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    let version = u32::try_from(raw_version)
        .ok()
        .filter(|version| *version >= 1)
        .ok_or_else(|| {
            _validation_error("database schema must set PRAGMA user_version >= 1".to_owned())
        })?;
    let objects = _collect_schema_objects(&expected)?;
    Ok(_ExpectedSchema { version, objects })
}

fn _validate_application_id(application_id: u32) -> Result<()> {
    if application_id == 0 || application_id > i32::MAX as u32 {
        return Err(_validation_error(format!(
            "database application_id {application_id} must be within 1..={}",
            i32::MAX
        )));
    }
    Ok(())
}

fn _validate_migrations(migrations: &[Migration], target_version: u32) -> Result<()> {
    let mut seen_from = BTreeSet::new();
    for migration in migrations {
        if migration.from < 1
            || migration.to != migration.from.saturating_add(1)
            || migration.to > target_version
        {
            return Err(_validation_error(format!(
                "invalid database migration step {} -> {} for target_version {target_version}",
                migration.from, migration.to
            )));
        }
        if !seen_from.insert(migration.from) {
            return Err(_validation_error(format!(
                "duplicate database migration step starting at version {}",
                migration.from
            )));
        }
    }
    Ok(())
}

fn _verify_schema(
    connection: &Connection,
    expected_application_id: u32,
    expected: &_ExpectedSchema
) -> Result<()> {
    let actual_app_id: i64 =
        connection.query_row("PRAGMA application_id;", [], |row| row.get(0))?;
    if actual_app_id != i64::from(expected_application_id) {
        return Err(_validation_error(format!(
            "database application_id {actual_app_id} does not match expected {expected_application_id}"
        )));
    }
    let actual_version: i64 = connection.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    if actual_version != i64::from(expected.version) {
        return Err(_validation_error(format!(
            "database user_version {actual_version} does not match expected {}",
            expected.version
        )));
    }
    if !_matches_schema(connection, expected)? {
        return Err(_validation_error(
            "database schema does not match expected target schema".to_owned()
        ));
    }
    Ok(())
}

fn _matches_schema(connection: &Connection, expected: &_ExpectedSchema) -> Result<bool> {
    Ok(_collect_schema_objects(connection)? == expected.objects)
}

fn _collect_schema_objects(connection: &Connection) -> Result<Vec<_SchemaObject>> {
    let mut statement = connection.prepare(
        "SELECT type, name, tbl_name, sql
         FROM sqlite_schema
         WHERE name NOT GLOB 'sqlite_*'
         ORDER BY type, name;"
    )?;
    let rows = statement.query_map([], |row| {
        let raw_sql: Option<String> = row.get(3)?;
        Ok(_SchemaObject {
            kind: row.get(0)?,
            name: row.get(1)?,
            table_name: row.get(2)?,
            normalized_sql: raw_sql.as_deref().map(_normalize_sql)
        })
    })?;
    rows.collect()
}

fn _normalize_sql(sql: &str) -> String {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    let mut prev_word = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment: `-- ... \n`
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment: `/* ... */`
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Quoted string literal (`'...'`) or identifier (`"..."` / `` `...` ``)
        if matches!(b, b'\'' | b'"' | b'`') {
            let quote = b;
            if prev_word {
                out.push(' ');
            }
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == quote {
                    if bytes.get(i + 1) == Some(&quote) {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            if quote == b'"'
                && i >= start + 2
                && bytes[i - 1] == b'"'
                && _is_simple_ascii_ident(&bytes[start + 1..i - 1])
            {
                out.push_str(&sql[start + 1..i - 1].to_ascii_uppercase());
            } else {
                out.push_str(&sql[start..i]);
            }
            prev_word = true;
            continue;
        }
        // Unquoted word or numeric token
        if b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii() {
            if prev_word {
                out.push(' ');
            }
            while i < sql.len() {
                let ch = sql[i..].chars().next().expect("valid utf-8 boundary");
                if ch.is_ascii_alphanumeric() || ch == '_' || !ch.is_ascii() {
                    if ch.is_ascii() {
                        out.push(ch.to_ascii_uppercase());
                    } else {
                        out.push(ch);
                    }
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            prev_word = true;
            continue;
        }
        // Punctuation or operator character
        out.push(b as char);
        i += 1;
        prev_word = false;
    }

    while out.ends_with(';') {
        out.pop();
    }
    out
}

fn _is_simple_ascii_ident(bytes: &[u8]) -> bool {
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

fn _read_header(connection: &Connection) -> Result<_DatabaseHeader> {
    let application_id = connection.query_row("PRAGMA application_id;", [], |row| row.get(0))?;
    let user_version = connection.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    let object_count = connection.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*';",
        [],
        |row| row.get(0)
    )?;
    Ok(_DatabaseHeader {
        application_id,
        user_version,
        object_count
    })
}

fn _parse_schema_version(raw: i64) -> Result<u32> {
    u32::try_from(raw)
        .ok()
        .filter(|version| *version >= 1)
        .ok_or_else(|| _validation_error(format!("invalid database user_version {raw}")))
}

fn _configure_connection(connection: &Connection) -> Result<()> {
    connection.execute_batch(&format!(
        "PRAGMA busy_timeout = {BUSY_TIMEOUT_MS};
         PRAGMA trusted_schema = OFF;
         PRAGMA foreign_keys = ON;"
    ))
}

fn _is_in_memory(path: &Path) -> bool {
    path == Path::new(":memory:")
}

fn _enable_wal_mode(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;"
    )
}

fn _remove_database_files(path: &Path) -> Result<()> {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return Err(Error::InvalidPath(path.to_path_buf()));
    };
    for candidate in [
        path.to_path_buf(),
        path.with_file_name(format!("{file_name}-wal")),
        path.with_file_name(format!("{file_name}-shm")),
        path.with_file_name(format!("{file_name}-journal"))
    ] {
        if let Err(error) = std::fs::remove_file(&candidate)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(_io_error(error));
        }
    }
    Ok(())
}

fn _restrict_database_permissions(path: &Path) -> Result<()> {
    _restrict_file_permissions(path)?;
    if let Some(file_name) = path.file_name().and_then(|name| name.to_str()) {
        for sidecar in [
            path.with_file_name(format!("{file_name}-wal")),
            path.with_file_name(format!("{file_name}-shm"))
        ] {
            _restrict_file_permissions_if_present(&sidecar)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn _restrict_file_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(_io_error)
}

#[cfg(unix)]
fn _restrict_file_permissions_if_present(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    match std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(_io_error(error))
    }
}

#[cfg(not(unix))]
fn _restrict_file_permissions(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(not(unix))]
fn _restrict_file_permissions_if_present(_path: &Path) -> Result<()> {
    Ok(())
}

fn _is_corrupt_or_not_db(error: &Error) -> bool {
    matches!(
        error,
        Error::SqliteFailure(sqlite_error, _)
            if matches!(
                sqlite_error.code,
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt
            )
    )
}

fn _inspect_error(error: Error) -> Result<DatabaseStatus> {
    if _is_corrupt_or_not_db(&error) {
        Ok(DatabaseStatus::Incompatible)
    } else {
        Err(error)
    }
}

fn _classify_open_error(error: Error) -> _OpenFailure {
    if _is_corrupt_or_not_db(&error) {
        _OpenFailure::Resettable(error)
    } else {
        _OpenFailure::Fatal(error)
    }
}

fn _validation_error(message: String) -> Error {
    Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message
    )))
}

fn _io_error(error: std::io::Error) -> Error {
    Error::ToSqlConversionFailure(Box::new(error))
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
