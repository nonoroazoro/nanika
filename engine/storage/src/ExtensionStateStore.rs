use std::path::Path;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;

use crate::{ExtensionState, ExtensionStateError, is_valid_extension_id};

pub const MAX_EXTENSION_STATE_BYTES: usize = 65_536;
// Revisions cross the JSON bridge and must remain exact in JavaScript.
const MAX_REVISION: u64 = 9_007_199_254_740_991;
const SCHEMA: &str = "
CREATE TABLE extension_state (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    extension_id TEXT NOT NULL CHECK (extension_id <> ''),
    schema_version INTEGER NOT NULL CHECK (schema_version BETWEEN 1 AND 4294967295),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    value TEXT NOT NULL CHECK (
        length(CAST(value AS BLOB)) <= 65536
        AND json_valid(value) AND json_type(value) = 'object'
    )
) STRICT, WITHOUT ROWID;
PRAGMA user_version=1;
";

/// Host-owned, namespace-bound document storage. Use on a storage worker only.
/// The caller authenticates the extension instance and validates its declared
/// schema before invoking this store; neither identity nor paths come from wire input.
pub struct ExtensionStateStore {
    _connection: Connection,
    _extension_id: String,
    _byte_limit: usize
}

impl ExtensionStateStore {
    pub fn open(
        path: &Path,
        extension_id: &str,
        byte_limit: usize
    ) -> Result<Self, ExtensionStateError> {
        if !is_valid_extension_id(extension_id)
            || !(2..=MAX_EXTENSION_STATE_BYTES).contains(&byte_limit)
        {
            return Err(ExtensionStateError::InvalidScope);
        }
        let connection = Self::_open(path)?;
        // State selection acknowledgements require a synced WAL commit. The
        // shared database default is NORMAL, suitable for its other owners.
        // fullfsync requests Darwin's stronger flush and is inert elsewhere.
        connection.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")?;
        Ok(Self {
            _connection: connection,
            _extension_id: extension_id.to_owned(),
            _byte_limit: byte_limit
        })
    }

    pub fn read(&self) -> Result<ExtensionState, ExtensionStateError> {
        Self::_read(&self._connection, &self._extension_id, self._byte_limit)
    }

    /// Compare and replace in one write transaction. A lost acknowledgement is
    /// resolved by read, never by assuming the native operation must be repeated.
    pub fn replace(
        &mut self,
        expected_revision: u64,
        schema_version: u32,
        value: &Value
    ) -> Result<ExtensionState, ExtensionStateError> {
        if !value.is_object() || schema_version == 0 {
            return Err(ExtensionStateError::InvalidDocument);
        }
        let bytes =
            serde_json::to_string(value).map_err(|_| ExtensionStateError::InvalidDocument)?;
        if bytes.len() > self._byte_limit {
            return Err(ExtensionStateError::InvalidDocument);
        }
        let transaction = self
            ._connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = Self::_read(&transaction, &self._extension_id, self._byte_limit)?;
        if current.revision != expected_revision {
            return Err(ExtensionStateError::Conflict {
                current_revision: current.revision
            });
        }
        if current.revision != 0 && schema_version < current.schema_version {
            return Err(ExtensionStateError::InvalidDocument);
        }
        if current.revision == MAX_REVISION {
            return Err(ExtensionStateError::RevisionExhausted);
        }
        let revision = current.revision + 1;
        transaction.execute(
            "INSERT INTO extension_state (singleton, extension_id, revision, value, schema_version) VALUES (1, ?1, ?2, ?3, ?4)
             ON CONFLICT(singleton) DO UPDATE SET revision=excluded.revision, value=excluded.value, schema_version=excluded.schema_version",
            params![self._extension_id, revision as i64, bytes, schema_version]
        )?;
        transaction.commit()?;
        Ok(ExtensionState {
            revision,
            schema_version,
            value: value.clone()
        })
    }

    // Pre-1.0 documents have an implicit format v1. Preserve their revision and payload.
    fn _open(path: &Path) -> Result<Connection, ExtensionStateError> {
        match nanika_database::open(path, SCHEMA) {
            Ok(connection) => Ok(connection),
            Err(rusqlite::Error::SqliteFailure(error, _))
                if error.extended_code == rusqlite::ffi::SQLITE_SCHEMA =>
            {
                let legacy = include_str!("extension-state-unversioned.sql");
                let mut connection = nanika_database::open(path, legacy)?;
                connection.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")?;
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let expected = Connection::open_in_memory()?;
                expected.execute_batch(legacy)?;
                let schema = |db: &Connection| -> rusqlite::Result<Vec<String>> {
                    db.prepare("SELECT json_array(type,name,tbl_name,sql) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY type,name")?
                        .query_map([], |row| row.get(0))?.collect()
                };
                if transaction.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))?
                    != 1
                    || schema(&transaction)? != schema(&expected)?
                {
                    return Err(ExtensionStateError::InvalidDocument);
                }
                transaction.execute_batch(
                    "ALTER TABLE extension_state RENAME TO legacy_extension_state;"
                )?;
                transaction.execute_batch(SCHEMA)?;
                transaction.execute_batch("INSERT INTO extension_state (singleton,extension_id,revision,value,schema_version) SELECT singleton,extension_id,revision,value,1 FROM legacy_extension_state; DROP TABLE legacy_extension_state;")?;
                transaction.commit()?;
                drop(connection);
                Ok(nanika_database::open(path, SCHEMA)?)
            }
            Err(error) => Err(error.into())
        }
    }

    fn _read(
        connection: &Connection,
        extension_id: &str,
        byte_limit: usize
    ) -> Result<ExtensionState, ExtensionStateError> {
        // Do not allocate an oversized stored value, even after external file damage.
        let record: Option<(String, i64, Option<String>, u32)> = connection
            .query_row(
                "SELECT extension_id, revision, CASE WHEN length(CAST(value AS BLOB)) <= ?1 THEN value END, schema_version
                 FROM extension_state WHERE singleton=1",
                params![byte_limit as i64],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            )
            .optional()?;
        let Some((owner, revision, bytes, schema_version)) = record else {
            return Ok(ExtensionState {
                revision: 0,
                schema_version: 1,
                value: serde_json::json!({})
            });
        };
        if owner != extension_id {
            return Err(ExtensionStateError::InvalidScope);
        }
        let revision = u64::try_from(revision).map_err(|_| ExtensionStateError::InvalidDocument)?;
        let value: Value = serde_json::from_str(
            bytes
                .as_deref()
                .ok_or(ExtensionStateError::InvalidDocument)?
        )
        .map_err(|_| ExtensionStateError::InvalidDocument)?;
        if !value.is_object() || revision == 0 || revision > MAX_REVISION || schema_version == 0 {
            return Err(ExtensionStateError::InvalidDocument);
        }
        Ok(ExtensionState {
            revision,
            schema_version,
            value
        })
    }
}

#[cfg(test)]
#[path = "../tests/ExtensionStateStore.rs"]
mod tests;
