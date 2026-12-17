use rusqlite::{Result, Transaction};

/// Declarative single-step schema migration between consecutive `PRAGMA user_version` values.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub from: u32,
    pub to: u32,
    pub up: fn(&Transaction<'_>) -> Result<()>
}
