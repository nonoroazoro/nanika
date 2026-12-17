CREATE TABLE extensions (
    extension_id TEXT PRIMARY KEY CHECK (extension_id <> ''),
    kind TEXT NOT NULL,
    version TEXT,
    install_path TEXT,
    package_digest TEXT,
    CHECK (
        (kind = 'built-in' AND version IS NULL AND install_path IS NULL AND package_digest IS NULL)
        OR (kind = 'external' AND version IS NOT NULL AND version <> '' AND install_path IS NOT NULL AND install_path <> '' AND package_digest IS NOT NULL AND package_digest <> '')
    )
) STRICT;
CREATE TABLE input_history (
    id INTEGER PRIMARY KEY,
    normalized_query TEXT NOT NULL UNIQUE CHECK (normalized_query <> ''),
    display_query TEXT NOT NULL CHECK (display_query <> ''),
    last_used_at INTEGER NOT NULL CHECK (last_used_at >= 0)
) STRICT;
CREATE INDEX input_history_last_used
ON input_history(last_used_at DESC, id DESC);
CREATE TABLE usage_stats (
    extension_id TEXT NOT NULL CHECK (extension_id <> ''),
    entry_id TEXT NOT NULL CHECK (entry_id <> ''),
    action_id TEXT NOT NULL CHECK (action_id <> ''),
    query_context TEXT NOT NULL,
    execution_count INTEGER NOT NULL CHECK (execution_count BETWEEN 1 AND 4294967295),
    last_executed_at INTEGER NOT NULL CHECK (last_executed_at >= 0),
    PRIMARY KEY (extension_id, entry_id, action_id, query_context),
    FOREIGN KEY (extension_id) REFERENCES extensions(extension_id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;
PRAGMA application_id=1312902728;
PRAGMA user_version=1;
