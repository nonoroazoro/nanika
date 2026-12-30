use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One complete, host-validated extension configuration snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct ExtensionConfiguration {
    values: BTreeMap<String, Value>
}

impl ExtensionConfiguration {
    pub fn new(values: BTreeMap<String, Value>) -> Self {
        Self { values }
    }

    pub fn values(&self) -> &BTreeMap<String, Value> {
        &self.values
    }

    /// Keep valid roots independent when a saved directory list contains malformed entries.
    pub fn directories(&self, key: &str, limit: usize) -> Vec<std::path::PathBuf> {
        self.values
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|value| value.len() <= 4096 && !value.chars().any(char::is_control))
            .map(std::path::Path::new)
            .filter(|path| path.is_absolute())
            .take(limit)
            .map(std::path::Path::to_path_buf)
            .collect()
    }

    pub fn into_values(self) -> BTreeMap<String, Value> {
        self.values
    }
}
