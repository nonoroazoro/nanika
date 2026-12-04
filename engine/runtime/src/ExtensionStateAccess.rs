use std::path::PathBuf;

/// Host-resolved state authority, copied from a validated installed manifest.
#[derive(Clone)]
pub struct ExtensionStateAccess {
    pub database: PathBuf,
    pub declaration: nanika_extension_package::ExtensionStateDeclaration,
    pub writable: bool
}
