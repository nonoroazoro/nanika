CREATE TABLE extension_state (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    extension_id TEXT NOT NULL CHECK (extension_id <> ''),
    revision INTEGER NOT NULL CHECK (revision BETWEEN 1 AND 9007199254740991),
    value TEXT NOT NULL CHECK (
        length(CAST(value AS BLOB)) <= 65536
        AND json_valid(value) AND json_type(value) = 'object'
    )
) STRICT, WITHOUT ROWID;
PRAGMA user_version=1;
