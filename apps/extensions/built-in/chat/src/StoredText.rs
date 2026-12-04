use rusqlite::{Connection, params};
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU64, Ordering}
};

static DATABASE: OnceLock<Result<Mutex<Connection>, String>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Disposable source storage. SQLite owns its temporary file and removes it at process exit.
/// No provider files are modified. Only requested chunks return to application memory.
#[derive(Debug)]
pub struct StoredText {
    id: u64,
    length: usize,
    failure: Option<String>
}
impl Default for StoredText {
    fn default() -> Self {
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            length: 0,
            failure: None
        }
    }
}
impl StoredText {
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }
    pub fn clear(&mut self) {
        self.failure = _database()
            .and_then(|database| {
                database
                    .execute("DELETE FROM text_chunks WHERE owner=?1", [self.id as i64])
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
            .err();
        self.length = 0;
    }
    pub fn push_str(&mut self, text: &str) {
        if self.failure.is_some() || text.is_empty() {
            return;
        }
        let result = (|| {
            let mut database = _database()?;
            let transaction = database.transaction().map_err(|error| error.to_string())?;
            let mut start = 0;
            while start < text.len() {
                let mut end = (start + 65_536).min(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                transaction
                    .execute(
                        "INSERT INTO text_chunks(owner,start,value) VALUES(?1,?2,?3)",
                        params![
                            self.id as i64,
                            (self.length + start) as i64,
                            &text.as_bytes()[start..end]
                        ]
                    )
                    .map_err(|error| error.to_string())?;
                start = end;
            }
            transaction.commit().map_err(|error| error.to_string())?;
            self.length += text.len();
            Ok::<_, String>(())
        })();
        self.failure = result.err();
    }
    pub fn read_range(&self, range: std::ops::Range<usize>) -> Result<String, String> {
        if let Some(error) = &self.failure {
            return Err(format!("Transcript storage failed: {error}"));
        }
        if range.end > self.length || range.start > range.end {
            return Err("Invalid transcript byte range".into());
        }
        let database = _database()?;
        let mut statement = database.prepare("SELECT start,value FROM text_chunks WHERE owner=?1 AND start<?2 AND start>=COALESCE((SELECT MAX(start) FROM text_chunks WHERE owner=?1 AND start<=?3),0) ORDER BY start").map_err(|error| error.to_string())?;
        let mut result = Vec::with_capacity(range.len());
        let rows = statement
            .query_map(
                params![self.id as i64, range.end as i64, range.start as i64],
                |row| Ok((row.get::<_, i64>(0)? as usize, row.get::<_, Vec<u8>>(1)?))
            )
            .map_err(|error| error.to_string())?;
        for row in rows {
            let (start, bytes) = row.map_err(|error| error.to_string())?;
            result.extend_from_slice(
                &bytes[range.start.saturating_sub(start)..(range.end - start).min(bytes.len())]
            );
        }
        if result.len() != range.len() {
            return Err("Transcript storage is incomplete".into());
        }
        String::from_utf8(result).map_err(|error| error.to_string())
    }
    pub fn read_all(&self) -> Result<String, String> {
        self.read_range(0..self.length)
    }
    pub fn equals(&self, text: &str) -> bool {
        self.length == text.len() && self.read_all().is_ok_and(|value| value == text)
    }
}
impl Drop for StoredText {
    fn drop(&mut self) {
        self.clear();
    }
}
fn _database() -> Result<std::sync::MutexGuard<'static, Connection>, String> {
    DATABASE.get_or_init(|| {
        let connection = Connection::open("").map_err(|error| error.to_string())?;
        connection.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA cache_size=-4096; PRAGMA temp_store=FILE; CREATE TABLE text_chunks(owner INTEGER NOT NULL,start INTEGER NOT NULL,value BLOB NOT NULL,PRIMARY KEY(owner,start)) WITHOUT ROWID;").map_err(|error| error.to_string())?;
        Ok(Mutex::new(connection))
    }).as_ref().map_err(Clone::clone)?.lock().map_err(|error| error.to_string())
}

impl PartialEq<&str> for StoredText {
    fn eq(&self, other: &&str) -> bool {
        self.equals(other)
    }
}
impl PartialEq<String> for StoredText {
    fn eq(&self, other: &String) -> bool {
        self.equals(other)
    }
}

#[cfg(test)]
#[path = "../tests/StoredText.rs"]
mod tests;
