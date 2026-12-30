use std::collections::BTreeSet;
use std::path::PathBuf;

use nanika_protocol::ExtensionConfiguration;

use crate::ApplicationError;

const ROOTS_KEY: &str = "application.roots";
const BUILTIN_SOURCE_PREFIX: &str = "application.builtin.";
const MAX_PATHS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationConfig {
    pub roots: Vec<PathBuf>,
    pub exclusions: Vec<PathBuf>,
    pub enabled_builtin_sources: BTreeSet<String>
}

impl ApplicationConfig {
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Self {
        Self {
            roots: configuration.directories(ROOTS_KEY, MAX_PATHS),
            exclusions: Vec::new(),
            enabled_builtin_sources: configuration
                .values()
                .iter()
                .filter(|(key, value)| {
                    key.starts_with(BUILTIN_SOURCE_PREFIX) && value.as_bool().unwrap_or(true)
                })
                .map(|(key, _)| key.clone())
                .collect()
        }
    }

    pub fn standard_roots() -> Result<Vec<PathBuf>, ApplicationError> {
        crate::platform::standard_roots()
    }
}
