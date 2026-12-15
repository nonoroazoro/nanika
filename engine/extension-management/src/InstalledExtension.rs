use std::path::PathBuf;
use std::sync::Arc;

use nanika_localization::ResourceSet;

use crate::{ExtensionContributions, ExtensionManifest, ExtensionPackageError, ExtensionProtocol};

/// Validated installed descriptor, independent of enablement or a live process.
#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub extension_id: String,
    pub name: nanika_protocol::LocalizedText,
    pub name_search_values: Vec<String>,
    pub configuration_search_values: std::collections::BTreeMap<String, Vec<String>>,
    pub icon: String,
    pub program: PathBuf,
    pub resource_root: PathBuf,
    pub localization: Option<Arc<ResourceSet>>,
    pub protocol: ExtensionProtocol,
    pub preferred_window_size: crate::PreferredWindowSize,
    pub activation: crate::ExtensionActivation,
    pub permissions: Vec<String>,
    pub state: Option<crate::ExtensionStateDeclaration>,
    pub contributes: ExtensionContributions
}

impl InstalledExtension {
    /// Admit package resources before publishing the descriptor or replacing an installed package.
    /// Completeness comes from the host inventory, never from an author-supplied identity flag.
    pub fn from_manifest(
        manifest: ExtensionManifest,
        program: PathBuf,
        resource_root: PathBuf,
        require_complete: bool
    ) -> Result<Self, ExtensionPackageError> {
        let localization = manifest
            .localization
            .as_ref()
            .map(|declaration| ResourceSet::load(&resource_root, declaration, require_complete))
            .transpose()
            .map_err(|error| {
                ExtensionPackageError::Manifest(format!("{}: localization: {error}", manifest.id))
            })?
            .map(Arc::new);
        let name_search_values = Self::_name_search_values(&manifest, localization.as_deref())?;
        Self::_validate_groups(&manifest)?;
        Self::_validate_contributions(&manifest, localization.as_deref())?;
        for command in &manifest.contributes.commands {
            nanika_localization::validate_action_presentation(
                std::slice::from_ref(&command.action),
                localization.as_deref()
            )
            .map_err(|error| {
                ExtensionPackageError::Manifest(format!(
                    "{}: command {}: {error}",
                    manifest.id, command.command
                ))
            })?;
        }
        let configuration_search_values = manifest
            .contributes
            .configuration
            .as_ref()
            .map(|configuration| configuration._prepare_presentation(localization.as_deref()))
            .transpose()
            .map_err(|error| {
                ExtensionPackageError::Manifest(format!("{}: configuration: {error}", manifest.id))
            })?
            .unwrap_or_default();
        Ok(Self {
            extension_id: manifest.id,
            name: manifest.name,
            name_search_values,
            configuration_search_values,
            icon: manifest.icon,
            program,
            resource_root,
            localization,
            protocol: manifest.runtime,
            preferred_window_size: manifest.preferred_window_size,
            activation: manifest.activation,
            permissions: manifest.permissions,
            state: manifest.state,
            contributes: manifest.contributes
        })
    }

    fn _validate_contributions(
        manifest: &ExtensionManifest,
        resources: Option<&ResourceSet>
    ) -> Result<(), ExtensionPackageError> {
        let mut fields = Vec::new();
        for command in &manifest.contributes.commands {
            fields.push((&command.command, "title", &command.title, 128));
            fields.push((&command.command, "description", &command.description, 512));
            fields.extend(
                command
                    .category
                    .iter()
                    .map(|text| (&command.command, "category", text, 128))
            );
            fields.extend(
                command
                    .keywords
                    .iter()
                    .map(|text| (&command.command, "keyword", text, 64))
            );
        }
        for view in &manifest.contributes.views {
            fields.push((&view.id, "title", &view.title, 128));
            fields.push((&view.id, "description", &view.description, 512));
            fields.extend(
                view.category
                    .iter()
                    .map(|text| (&view.id, "category", text, 128))
            );
            fields.extend(
                view.keywords
                    .iter()
                    .map(|text| (&view.id, "keyword", text, 64))
            );
        }
        for (id, field, text, maximum) in fields {
            if let nanika_protocol::LocalizedText::Message(_) = text {
                let error = |detail| {
                    ExtensionPackageError::Manifest(format!(
                        "{}: contribution {id} {field}: {detail}",
                        manifest.id
                    ))
                };
                let resources = resources
                    .ok_or_else(|| error("localization resources are required".to_owned()))?;
                for locale in [
                    nanika_localization::SupportedLocale::English,
                    nanika_localization::SupportedLocale::SimplifiedChinese
                ] {
                    for platform in ["macos", "windows"] {
                        let rendered = resources
                            .format(locale, text, platform, maximum, false)
                            .map_err(error)?;
                        if rendered.chars().any(char::is_control) {
                            return Err(error("invalid control character".to_owned()));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn _validate_groups(manifest: &ExtensionManifest) -> Result<(), ExtensionPackageError> {
        let definitions = manifest
            .contributes
            .commands
            .iter()
            .filter_map(|command| command.action.group.as_ref())
            .chain(
                manifest
                    .contributes
                    .configuration
                    .iter()
                    .flat_map(|configuration| {
                        configuration
                            .properties
                            .values()
                            .filter_map(|property| property.group.as_ref())
                            .chain(
                                configuration
                                    .actions
                                    .iter()
                                    .filter_map(|item| item.action.group.as_ref())
                            )
                    })
            );
        let quick_menu = manifest
            .contributes
            .configuration
            .as_ref()
            .map_or(&[][..], |configuration| &configuration.quick_menu);
        crate::configuration_contribution::validate_presentation_groups(definitions, quick_menu)
            .map_err(|error| ExtensionPackageError::Manifest(format!("{}: {error}", manifest.id)))
    }

    fn _name_search_values(
        manifest: &ExtensionManifest,
        resources: Option<&ResourceSet>
    ) -> Result<Vec<String>, ExtensionPackageError> {
        let values = nanika_localization::text_search_values(
            &manifest.name,
            resources,
            nanika_platform::target_platform().as_str(),
            128,
            |name| {
                crate::extension_manifest::_validate_name(name).map_err(|error| error.to_string())
            }
        )
        .map_err(|error| {
            ExtensionPackageError::Manifest(format!("{}: name: {error}", manifest.id))
        })?;
        Ok(values)
    }
}
