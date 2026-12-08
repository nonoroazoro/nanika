//! SQLite connection and exact-schema admission shared by independently owned databases.
#![forbid(unsafe_code)]

use rusqlite::{Connection, Result, Transaction, TransactionBehavior};
use std::path::Path;

type SchemaObjects = Vec<(String, String, String, String)>;

/// Open only the current schema. Owners choose transactions and handle failures.
/// Existing mismatched databases are rejected without migration, repair, or deletion.
pub fn open(path: impl AsRef<Path>, schema: &str) -> Result<Connection> {
    _open(
        path.as_ref(),
        schema,
        None::<fn(&Transaction<'_>, u32) -> Result<bool>>
    )
}

/// Open the current schema, running `upgrade` inside an immediate transaction when an
/// existing database does not yet match `(expected_version, expected_objects)`.
pub fn open_with_upgrade<F>(path: impl AsRef<Path>, schema: &str, upgrade: F) -> Result<Connection>
where
    F: FnOnce(&Transaction<'_>, u32) -> Result<bool>
{
    _open(path.as_ref(), schema, Some(upgrade))
}

fn _open<F>(path: &Path, schema: &str, upgrade: Option<F>) -> Result<Connection>
where
    F: FnOnce(&Transaction<'_>, u32) -> Result<bool>
{
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                Some(error.to_string())
            )
        })?;
    }
    let mut connection = Connection::open(path)?;
    connection.execute_batch("PRAGMA busy_timeout=100; PRAGMA foreign_keys=ON;")?;
    let (expected_version, expected_objects) = _expected_schema(schema)?;
    let (version, objects) = _read_schema_state(&mut connection)?;
    let initialize = objects.is_empty() && version == 0;
    if !initialize && (version != expected_version || objects != expected_objects) {
        let Some(upgrade) = upgrade else {
            return Err(_unsupported_schema());
        };
        _run_upgrade(
            &mut connection,
            expected_version,
            &expected_objects,
            upgrade
        )?;
    }
    _enable_wal_mode(&connection)?;
    connection.execute_batch("PRAGMA synchronous=NORMAL;")?;
    if initialize {
        _initialize_schema(&mut connection, schema, expected_version, &expected_objects)?;
    }
    Ok(connection)
}

fn _read_schema_state(connection: &mut Connection) -> Result<(u32, SchemaObjects)> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
    let version: u32 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let objects = _objects(&transaction)?;
    Ok((version, objects))
}

fn _run_upgrade<F>(
    connection: &mut Connection,
    expected_version: u32,
    expected_objects: &SchemaObjects,
    upgrade: F
) -> Result<()>
where
    F: FnOnce(&Transaction<'_>, u32) -> Result<bool>
{
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current_version: u32 =
        transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let current_objects = _objects(&transaction)?;
    if current_version != expected_version || &current_objects != expected_objects {
        if !upgrade(&transaction, current_version)? {
            return Err(_unsupported_schema());
        }
        let upgraded_version: u32 =
            transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if upgraded_version != expected_version || &_objects(&transaction)? != expected_objects {
            return Err(_unsupported_schema());
        }
    }
    transaction.commit()
}

fn _enable_wal_mode(connection: &Connection) -> Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    loop {
        match connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0)) {
            Ok(_) => return Ok(()),
            // Converting a fresh rollback-journal database to WAL upgrades SHARED -> EXCLUSIVE,
            // where SQLite returns SQLITE_BUSY immediately without waiting for busy_timeout.
            Err(rusqlite::Error::SqliteFailure(error, _))
                if matches!(
                    error.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(error) => return Err(error)
        }
    }
}

fn _initialize_schema(
    connection: &mut Connection,
    schema: &str,
    expected_version: u32,
    expected_objects: &SchemaObjects
) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current_version: u32 =
        transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let current_objects = _objects(&transaction)?;
    if current_objects.is_empty() && current_version == 0 {
        transaction.execute_batch(schema)?;
    } else if current_version != expected_version || &current_objects != expected_objects {
        return Err(_unsupported_schema());
    }
    transaction.commit()
}

/// Check whether `transaction` exactly matches the objects and `user_version` in `schema`.
pub fn matches_schema(transaction: &Transaction<'_>, schema: &str) -> Result<bool> {
    let (expected_version, expected_objects) = _expected_schema(schema)?;
    let version: u32 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(version == expected_version && _objects(transaction)? == expected_objects)
}

fn _expected_schema(schema: &str) -> Result<(u32, SchemaObjects)> {
    let expected = Connection::open_in_memory()?;
    expected.execute_batch(schema)?;
    let version: u32 = expected.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let objects = _objects(&expected)?;
    Ok((version, objects))
}

fn _unsupported_schema() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
        Some("unsupported database schema; existing data was not modified".to_owned())
    )
}

fn _objects(connection: &Connection) -> Result<SchemaObjects> {
    connection.prepare(
        "SELECT type, name, tbl_name, sql FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY type, name",
    )?.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?.collect()
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
