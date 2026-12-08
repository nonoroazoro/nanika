//! Shared manifest validation and atomic external extension package lifecycle.

#![forbid(unsafe_code)]

#[path = "CommandContribution.rs"]
mod command_contribution;
#[path = "ConfigurationContribution.rs"]
mod configuration_contribution;
#[path = "ConfigurationProperty.rs"]
mod configuration_property;
#[path = "ConfigurationSchema.rs"]
mod configuration_schema;
#[path = "ExtensionContributions.rs"]
mod extension_contributions;
#[path = "ExtensionManifest.rs"]
mod extension_manifest;
#[path = "ExtensionStateDeclaration.rs"]
mod extension_state_declaration;
pub use extension_state_declaration::ExtensionStateDeclaration;
#[path = "ExtensionPackageError.rs"]
mod extension_package_error;
#[path = "ExtensionProtocol.rs"]
mod extension_protocol;
#[path = "ExtensionResolutionError.rs"]
mod extension_resolution_error;
#[path = "ExtensionTarget.rs"]
mod extension_target;
#[path = "InstalledExtension.rs"]
mod installed_extension;
mod package;
#[path = "PackageOperation.rs"]
mod package_operation;
#[path = "PackageRepairOutcome.rs"]
mod package_repair_outcome;
#[path = "PackageTransaction.rs"]
mod package_transaction;
#[path = "PreferredWindowSize.rs"]
mod preferred_window_size;
#[path = "RootSearchContribution.rs"]
mod root_search_contribution;
#[path = "StagedPackage.rs"]
mod staged_package;
#[path = "StagingDirectory.rs"]
mod staging_directory;
#[path = "ViewContribution.rs"]
mod view_contribution;
pub use preferred_window_size::PreferredWindowSize;

pub use command_contribution::*;
pub use configuration_contribution::*;
pub use configuration_property::*;
pub use configuration_schema::*;
pub use extension_contributions::*;
pub use extension_manifest::*;
pub use extension_package_error::*;
pub use extension_protocol::*;
pub use extension_resolution_error::*;
pub use extension_target::*;
pub use installed_extension::*;
pub use package::*;
pub(crate) use package_operation::*;
pub use package_repair_outcome::PackageRepairOutcome;
pub(crate) use package_transaction::*;
pub use root_search_contribution::*;
pub(crate) use staged_package::*;
pub(crate) use staging_directory::*;
pub use view_contribution::*;
#[path = "ExtensionActivation.rs"]
mod extension_activation;
pub use extension_activation::*;

#[path = "ConfigurationPersistence.rs"]
mod configuration_persistence;
pub use configuration_persistence::*;

#[path = "RootSearchMode.rs"]
mod root_search_mode;
pub use root_search_mode::RootSearchMode;

#[path = "SettingsAction.rs"]
mod settings_action;
pub use settings_action::SettingsAction;

#[path = "ConfigurationMenuItem.rs"]
mod configuration_menu_item;
pub use configuration_menu_item::ConfigurationMenuItem;
#[path = "ConfigurationMenuGroup.rs"]
mod configuration_menu_group;
pub use configuration_menu_group::ConfigurationMenuGroup;
