mod archive;
mod lifecycle;
mod manifest_validation;
mod resolution;

pub use lifecycle::{
    install_package, remove_extension, repair_package_transaction, set_extension_enabled,
    update_package
};
pub use manifest_validation::{
    load_extension_manifest, parse_extension_manifest, validate_extension_contributions,
    validate_extension_manifest
};
pub use resolution::resolve_installed_extensions;
