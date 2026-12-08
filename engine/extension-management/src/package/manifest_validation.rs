use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use jsonc_parser::{ParseOptions, parse_to_serde_value};
use semver::{Version, VersionReq};

use crate::package::archive::validate_relative_path;
use crate::{
    CommandContribution, ExtensionContributions, ExtensionManifest, ExtensionPackageError,
    ExtensionProtocol, ExtensionTarget, ViewContribution
};

const MANIFEST_FORMAT: &str = "nanika-extension";
const MANIFEST_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_COMMANDS: usize = 64;
const MAX_VIEWS: usize = 64;
const MAX_CONTRIBUTION_KEYWORDS: usize = 16;

/// Read a bounded manifest for package admission or authoring tools.
pub fn load_extension_manifest(
    path: impl AsRef<Path>
) -> Result<ExtensionManifest, ExtensionPackageError> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() == 0 || metadata.len() > MAX_MANIFEST_BYTES {
        return Err(ExtensionPackageError::Manifest(
            "manifest size is invalid".to_owned()
        ));
    }
    let mut text = String::new();
    // Bound the read itself: the file can grow after its metadata was checked.
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut text)?;
    parse_extension_manifest(&text)
}

/// Parse and validate the manifest contract shared by built-in and external extensions.
pub fn parse_extension_manifest(source: &str) -> Result<ExtensionManifest, ExtensionPackageError> {
    if source.is_empty() || source.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(ExtensionPackageError::Manifest(
            "manifest size is invalid".to_owned()
        ));
    }
    let manifest = parse_to_serde_value(source, &ParseOptions::default())
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    validate_extension_manifest(&manifest)?;
    Ok(manifest)
}

/// Validate one extension manifest independently of its distribution identity.
pub fn validate_extension_manifest(
    manifest: &ExtensionManifest
) -> Result<(), ExtensionPackageError> {
    if manifest.format != MANIFEST_FORMAT || manifest.manifest_version != MANIFEST_VERSION {
        return Err(ExtensionPackageError::Manifest(
            "unsupported manifest format".to_owned()
        ));
    }
    manifest
        .runtime
        .validate()
        .map_err(ExtensionPackageError::Manifest)?;
    if !nanika_storage::is_valid_extension_id(&manifest.id) {
        return Err(ExtensionPackageError::Manifest(
            "invalid extension id".to_owned()
        ));
    }
    if let Some(localization) = &manifest.localization {
        localization.validate().map_err(|error| {
            ExtensionPackageError::Manifest(format!("{}: localization: {error}", manifest.id))
        })?;
    }
    match &manifest.name {
        nanika_protocol::LocalizedText::Literal(name) => {
            crate::extension_manifest::_validate_name(name)?
        }
        nanika_protocol::LocalizedText::Translated(value) => {
            value.validate().map_err(ExtensionPackageError::Manifest)?;
            for name in value.values() {
                crate::extension_manifest::_validate_name(name)?;
            }
        }
        nanika_protocol::LocalizedText::Message(reference) => {
            reference
                .validate()
                .map_err(ExtensionPackageError::Manifest)?;
            if manifest.localization.is_none() {
                return Err(ExtensionPackageError::Manifest(format!(
                    "{}: name requires localization resources",
                    manifest.id
                )));
            }
        }
    }
    _validate_icon_path(&manifest.icon)?;
    let _ = Version::parse(&manifest.version)
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    let host_requirement = VersionReq::parse(&manifest.host_api)
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    let host_version = Version::parse(env!("CARGO_PKG_VERSION"))
        .map_err(|error| ExtensionPackageError::Manifest(error.to_string()))?;
    if !host_requirement.matches(&host_version) {
        return Err(ExtensionPackageError::Manifest(format!(
            "host API requirement {} does not match {}",
            manifest.host_api, host_version
        )));
    }
    if manifest.targets.is_empty() {
        return Err(ExtensionPackageError::Manifest(
            "manifest has no target entrypoints".to_owned()
        ));
    }
    for (target, entrypoint) in &manifest.targets {
        if !matches!(
            target.as_str(),
            "x86_64-pc-windows-msvc" | "aarch64-apple-darwin" | "x86_64-apple-darwin"
        ) {
            return Err(ExtensionPackageError::Manifest(format!(
                "unsupported extension target: {target}"
            )));
        }
        validate_target_entrypoint(target, entrypoint)?;
    }
    if !manifest.capabilities.is_empty() {
        return Err(ExtensionPackageError::Manifest(
            "extension capabilities are reserved for a future manifest version".to_owned()
        ));
    }
    let mut permissions = HashSet::new();
    for permission in &manifest.permissions {
        if !matches!(
            permission.as_str(),
            "process.launch"
                | "state.read"
                | "state.write"
                | "clipboard.write"
                | "files.reveal"
                | "system.lock"
                | "system.sleep"
                | "system.displays"
                | "system.logout"
                | "system.restart"
                | "system.shutdown"
                | "system.trash.open"
                | "system.trash.empty"
        ) {
            return Err(ExtensionPackageError::Manifest(format!(
                "unsupported extension permission: {permission}"
            )));
        }
        if !permissions.insert(permission) {
            return Err(ExtensionPackageError::Manifest(format!(
                "duplicate extension permission: {permission}"
            )));
        }
    }
    let state_read = manifest
        .permissions
        .iter()
        .any(|value| value == "state.read");
    let state_write = manifest
        .permissions
        .iter()
        .any(|value| value == "state.write");
    if manifest.state.is_some() != state_read || (state_write && !state_read) {
        return Err(ExtensionPackageError::Manifest(
            "state requires a declaration and state.read permission; state.write also requires state.read"
                .into()
        ));
    }
    if let Some(state) = &manifest.state {
        state.validate_definition().map_err(|error| {
            ExtensionPackageError::Manifest(format!("extension state: {error}"))
        })?;
    }
    let mut dependencies = HashSet::new();
    for dependency in &manifest.dependencies {
        if !nanika_storage::is_valid_extension_id(dependency) {
            return Err(ExtensionPackageError::Manifest(format!(
                "invalid extension dependency: {dependency}"
            )));
        }
        if dependency == &manifest.id {
            return Err(ExtensionPackageError::Manifest(
                "an extension cannot depend on itself".to_owned()
            ));
        }
        if !dependencies.insert(dependency) {
            return Err(ExtensionPackageError::Manifest(format!(
                "duplicate extension dependency: {dependency}"
            )));
        }
    }
    if !manifest.dependencies.is_empty() {
        return Err(ExtensionPackageError::Manifest(
            "extension dependencies require a future dependency resolver".to_owned()
        ));
    }
    if manifest.activation == crate::ExtensionActivation::OnDemand
        && manifest.contributes.root_search.is_some()
    {
        return Err(ExtensionPackageError::Manifest(
            "onDemand activation requires a Nanika extension without dynamic Root Search"
                .to_owned()
        ));
    }
    validate_extension_contributions(manifest.runtime, &manifest.contributes)?;
    Ok(())
}

pub(crate) fn reject_external_builtin_identity(
    manifest: &ExtensionManifest,
    built_in_ids: &[String]
) -> Result<(), ExtensionPackageError> {
    if built_in_ids.contains(&manifest.id) {
        return Err(ExtensionPackageError::Manifest(
            "external packages cannot use a built-in extension id".to_owned()
        ));
    }
    Ok(())
}

/// Validate the shared contribution contract used by built-in and external extensions.
pub fn validate_extension_contributions(
    protocol: ExtensionProtocol,
    contributions: &ExtensionContributions
) -> Result<(), ExtensionPackageError> {
    protocol
        .validate()
        .map_err(ExtensionPackageError::Manifest)?;
    validate_command_contributions(&contributions.commands)?;
    validate_view_contributions(&contributions.views)?;
    let command_ids = contributions
        .commands
        .iter()
        .map(|command| command.command.as_str())
        .collect::<HashSet<_>>();
    if contributions
        .views
        .iter()
        .any(|view| command_ids.contains(view.id.as_str()))
    {
        return Err(ExtensionPackageError::Manifest(
            "extension contribution ids must be unique across commands and views".to_owned()
        ));
    }
    if let Some(configuration) = &contributions.configuration {
        configuration
            .validate()
            .map_err(ExtensionPackageError::Manifest)?;
    }
    Ok(())
}

pub(crate) fn target_entrypoint(
    manifest: &ExtensionManifest,
    target: &str
) -> Result<PathBuf, ExtensionPackageError> {
    let target_entrypoint = manifest.targets.get(target).ok_or_else(|| {
        ExtensionPackageError::Manifest(format!("package does not support target {target}"))
    })?;
    validate_target_entrypoint(target, target_entrypoint)?;
    Ok(PathBuf::from(&target_entrypoint.entrypoint))
}

fn validate_command_contributions(
    commands: &[CommandContribution]
) -> Result<(), ExtensionPackageError> {
    if commands.len() > MAX_COMMANDS {
        return Err(ExtensionPackageError::Manifest(
            "extension contributes too many commands".to_owned()
        ));
    }
    let mut ids = HashSet::new();
    for command in commands {
        nanika_protocol::validate_actions(std::slice::from_ref(&command.action))
            .map_err(ExtensionPackageError::Manifest)?;
        if command.action.id != nanika_protocol::COMMAND_EXECUTE_ACTION_ID {
            return Err(ExtensionPackageError::Manifest(
                "static command action id must be command.execute".to_owned()
            ));
        }
        _validate_contribution_entry(
            ContributionEntry {
                kind: "command",
                id: &command.command,
                icon: command.icon.as_deref(),
                title: &command.title,
                description: &command.description,
                category: command.category.as_ref(),
                keywords: &command.keywords
            },
            &mut ids
        )?;
    }
    Ok(())
}

fn validate_view_contributions(views: &[ViewContribution]) -> Result<(), ExtensionPackageError> {
    if views.len() > MAX_VIEWS {
        return Err(ExtensionPackageError::Manifest(
            "extension contributes too many views".to_owned()
        ));
    }
    let mut ids = HashSet::new();
    for view in views {
        _validate_contribution_entry(
            ContributionEntry {
                kind: "view",
                id: &view.id,
                icon: view.icon.as_deref(),
                title: &view.title,
                description: &view.description,
                category: view.category.as_ref(),
                keywords: &view.keywords
            },
            &mut ids
        )?;
    }
    Ok(())
}

struct ContributionEntry<'a> {
    kind: &'a str,
    id: &'a str,
    icon: Option<&'a str>,
    title: &'a nanika_protocol::LocalizedText,
    description: &'a nanika_protocol::LocalizedText,
    category: Option<&'a nanika_protocol::LocalizedText>,
    keywords: &'a [nanika_protocol::LocalizedText]
}

fn _validate_contribution_entry<'a>(
    entry: ContributionEntry<'a>,
    seen_ids: &mut HashSet<&'a str>
) -> Result<(), ExtensionPackageError> {
    let ContributionEntry {
        kind,
        id,
        icon,
        title,
        description,
        category,
        keywords
    } = entry;
    if let Some(icon) = icon {
        _validate_icon_path(icon)?;
    }
    if !is_valid_contribution_id(id) || id == nanika_protocol::SETTINGS_ENTRY_ID {
        return Err(ExtensionPackageError::Manifest(format!(
            "extension {kind} id is invalid"
        )));
    }
    if !seen_ids.insert(id) {
        return Err(ExtensionPackageError::Manifest(format!(
            "extension {kind} ids must be unique"
        )));
    }
    validate_contribution_text(kind, "title", title, 128)?;
    validate_contribution_text(kind, "description", description, 512)?;
    if let Some(category) = category {
        validate_contribution_text(kind, "category", category, 128)?;
    }
    if keywords.len() > MAX_CONTRIBUTION_KEYWORDS {
        return Err(ExtensionPackageError::Manifest(format!(
            "extension {kind} has too many keywords"
        )));
    }
    for keyword in keywords {
        validate_contribution_text(kind, "keyword", keyword, 64)?;
    }
    Ok(())
}

fn validate_contribution_text(
    contribution: &str,
    field: &str,
    value: &nanika_protocol::LocalizedText,
    maximum_chars: usize
) -> Result<(), ExtensionPackageError> {
    let error = |detail| {
        ExtensionPackageError::Manifest(format!("extension {contribution} {field}: {detail}"))
    };
    value
        .validate_literals(|value| {
            if value.trim().is_empty()
                || value.chars().count() > maximum_chars
                || value.chars().any(char::is_control)
            {
                Err("invalid text".to_owned())
            } else {
                Ok(())
            }
        })
        .map_err(error)
}

fn is_valid_contribution_id(value: &str) -> bool {
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    value.len() <= 128
        && first.is_ascii_lowercase()
        && bytes.all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'_')
        })
}

fn validate_target_entrypoint(
    target: &str,
    target_entrypoint: &ExtensionTarget
) -> Result<(), ExtensionPackageError> {
    let ExtensionTarget { entrypoint } = target_entrypoint;
    let path = PathBuf::from(entrypoint);
    validate_relative_path(&path)?;
    let expected = Path::new("bin").join(target);
    let relative_entrypoint = path.strip_prefix(&expected).map_err(|_| {
        ExtensionPackageError::Manifest("entrypoint must be under bin/<target>".to_owned())
    })?;
    if relative_entrypoint.as_os_str().is_empty() {
        return Err(ExtensionPackageError::Manifest(
            "entrypoint must be under bin/<target>".to_owned()
        ));
    }
    Ok(())
}

fn _validate_icon_path(path: &str) -> Result<(), ExtensionPackageError> {
    if !nanika_protocol::is_valid_package_icon_path(path) {
        return Err(ExtensionPackageError::Manifest(
            "icon must name a PNG file inside the extension package".into()
        ));
    }
    Ok(())
}
