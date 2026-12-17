/// Read-only format admission state of a JSONC configuration file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigStatus {
    /// File does not exist yet.
    Absent,
    /// File parses cleanly as a JSON object at the current format version.
    Current { version: u32 },
    /// File declares an older format version and requires explicit migration.
    UpgradeRequired {
        current_version: u32,
        target_version: u32
    },
    /// File declares a newer format version than this build supports.
    UnsupportedNewer {
        current_version: u32,
        target_version: u32
    },
    /// File is malformed JSONC, not an object, or has a missing/invalid `formatVersion`.
    Invalid
}
