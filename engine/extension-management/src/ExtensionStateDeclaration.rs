use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ConfigurationSchema, ConfigurationValueType};

/// One non-settings document using the same bounded JSON subset as configuration.
/// No presentation, defaults or settings mutation authority is implied.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtensionStateDeclaration {
    /// Current write format, independent of manifest, protocol and CAS revisions.
    pub schema_version: u32,
    /// Historical read formats keyed by canonical positive decimal versions.
    /// Keep max_bytes large enough for both old documents and their replacements.
    #[serde(default)]
    pub readable_schemas: std::collections::BTreeMap<String, ConfigurationSchema>,
    pub max_bytes: usize,
    pub schema: ConfigurationSchema
}

impl ExtensionStateDeclaration {
    pub fn validate_value(&self, value: &Value) -> Result<(), String> {
        self.schema.validate_value(value)?;
        self._validate_size(value)
    }

    /// Historical formats are admitted for extension-owned migration, never for writes.
    pub fn validate_read(&self, version: u32, value: &Value) -> Result<(), String> {
        if version == self.schema_version {
            return self.validate_value(value);
        }
        self.readable_schemas
            .get(&version.to_string())
            .ok_or_else(|| format!("unsupported state schema version {version}"))?
            .validate_value(value)?;
        self._validate_size(value)
    }

    pub(crate) fn validate_definition(&self) -> Result<(), String> {
        if self.schema_version == 0 || self.readable_schemas.len() > 16 {
            return Err(
                "state requires a positive schemaVersion and at most 16 historical schemas".into()
            );
        }
        for (version, schema) in &self.readable_schemas {
            let number = version
                .parse::<u32>()
                .map_err(|_| "invalid historical state version")?;
            if number == 0
                || number.to_string() != *version
                || number >= self.schema_version
                || schema.value_type != ConfigurationValueType::Object
            {
                return Err("historical state schemas must be older object formats".into());
            }
            schema.validate_definition()?;
        }
        if !(2..=nanika_storage::MAX_EXTENSION_STATE_BYTES).contains(&self.max_bytes) {
            return Err("extension state maxBytes must be between 2 and 65536".into());
        }
        if self.schema.value_type != ConfigurationValueType::Object {
            return Err("extension state schema must describe an object".into());
        }
        self.schema.validate_definition()?;
        // Absent state has a defined empty value. A declaration must admit it.
        self.validate_value(&serde_json::json!({}))
    }

    fn _validate_size(&self, value: &Value) -> Result<(), String> {
        let mut bytes = vec![
            0;
            self.max_bytes
                .min(nanika_storage::MAX_EXTENSION_STATE_BYTES)
        ];
        if serde_json::to_writer(bytes.as_mut_slice(), value).is_err() {
            return Err(format!("extension state exceeds {} bytes", self.max_bytes));
        }
        Ok(())
    }
}
