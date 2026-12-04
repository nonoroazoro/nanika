use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ConfigurationSchema, ConfigurationValueType};

/// One non-settings document using the same bounded JSON subset as configuration.
/// No presentation, defaults or settings mutation authority is implied.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtensionStateDeclaration {
    pub max_bytes: usize,
    pub schema: ConfigurationSchema
}

impl ExtensionStateDeclaration {
    pub fn validate_value(&self, value: &Value) -> Result<(), String> {
        self.schema.validate_value(value)?;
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

    pub(crate) fn validate_definition(&self) -> Result<(), String> {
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
}
