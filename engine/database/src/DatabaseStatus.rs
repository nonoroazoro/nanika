/// Read-only admission state of a SQLite database relative to a target schema.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatabaseStatus {
    /// File does not exist yet or is an uninitialized empty SQLite database.
    Uninitialized,
    /// Database matches the expected `application_id`, `user_version`, and schema.
    Current { version: u32 },
    /// Database belongs to this owner at an older `user_version`; explicit migration is required.
    UpgradeRequired {
        current_version: u32,
        target_version: u32
    },
    /// Database was written by a newer `user_version` than this build supports.
    UnsupportedNewer {
        current_version: u32,
        target_version: u32
    },
    /// Database is corrupt, belongs to a different `application_id`, or drifted from the target schema.
    Incompatible
}
