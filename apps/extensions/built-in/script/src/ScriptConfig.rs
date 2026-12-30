use std::path::PathBuf;

use nanika_protocol::ExtensionConfiguration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptConfig {
    pub roots: Vec<PathBuf>
}

impl ScriptConfig {
    pub fn from_configuration(configuration: &ExtensionConfiguration) -> Self {
        Self {
            roots: configuration.directories("script.roots", 256)
        }
    }
}
