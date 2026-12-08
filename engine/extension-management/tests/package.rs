use std::io::Write;

use nanika_config::{ConfigStore, ExtensionRegistryConfig};
use nanika_extension_package::{
    CommandContribution, ExtensionContributions, ExtensionProtocol, ViewContribution,
    install_package, parse_extension_manifest, remove_extension, resolve_installed_extensions,
    set_extension_enabled, update_package, validate_extension_contributions
};
use nanika_storage::{ExtensionKind, HostDatabase, NanikaPaths, StoredExtension};
use zip::write::SimpleFileOptions;

#[path = "package/localization.rs"]
mod localization;

#[test]
fn authoring_manifest_reader_reuses_admission_and_rejects_empty_or_oversized_files() {
    let root = temporary_root("authoring-manifest");
    cleanup(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("manifest.jsonc");
    std::fs::write(
        &path,
        include_str!("../../../apps/extensions/examples/localized/manifest.jsonc")
    )
    .unwrap();
    assert_eq!(
        nanika_extension_package::load_extension_manifest(&path)
            .unwrap()
            .id,
        "org.example.localized"
    );
    for size in [0, 4 * 1024 * 1024] {
        std::fs::File::create(&path).unwrap().set_len(size).unwrap();
        assert!(
            nanika_extension_package::load_extension_manifest(&path)
                .unwrap_err()
                .to_string()
                .contains("manifest size is invalid")
        );
    }
    std::fs::write(&path, "{ invalid }").unwrap();
    assert!(nanika_extension_package::load_extension_manifest(&path).is_err());
    cleanup(&root);
}

#[test]
fn host_inventory_reserves_identity_before_install_and_during_resolution() {
    let root = temporary_root("host-inventory");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).unwrap();
    let package = root.join("example.nanika");
    create_package(&package, false);
    let reserved = vec!["com.example.extension".to_owned()];
    let error = install_package(&package, &paths, &store, &reserved).unwrap_err();
    assert!(error.to_string().contains("built-in extension id"));
    let database = HostDatabase::open(paths.host_database()).unwrap();
    assert!(database.load_extensions().unwrap().is_empty());
    install_package(&package, &paths, &store, &[]).unwrap();
    let records = database.load_extensions().unwrap();
    let (active, errors) = resolve_installed_extensions(&paths, &records, &reserved);
    assert!(active.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("built-in extension id"));
    drop(database);
    cleanup(&root);
}

#[test]
fn package_install_enablement_resolution_and_removal_round_trip() {
    let root = temporary_root("round-trip");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);

    let installed = install_package(&package, &paths, &store, &[]).expect("install package");
    assert_eq!(installed.extension_id, "com.example.extension");
    assert_eq!(
        installed.protocol,
        ExtensionProtocol::Nanika {
            protocol_version: 1
        }
    );
    assert!(installed.program.is_file());
    assert!(installed.resource_root.join("manifest.jsonc").is_file());
    assert_eq!(installed.icon, "assets/icon.png");
    assert!(installed.localization.is_none());

    let database = HostDatabase::open(paths.host_database()).expect("database");
    let records = database.load_extensions().expect("load extensions");
    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);
    assert!(errors.is_empty());
    assert_eq!(active.len(), 1);

    set_extension_enabled("com.example.extension", false, &paths, &store)
        .expect("disable extension");
    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);
    assert!(errors.is_empty());
    assert_eq!(active.len(), 1, "disabled extensions remain discoverable");
    assert_eq!(
        active[0].resource_root,
        installed.resource_root.canonicalize().unwrap()
    );
    assert!(
        !ExtensionRegistryConfig::load(&store)
            .unwrap()
            .is_enabled("com.example.extension")
    );

    drop(database);
    remove_extension("com.example.extension", &paths, &store).expect("remove extension");
    assert!(
        HostDatabase::open(paths.host_database())
            .expect("database")
            .extension("com.example.extension")
            .expect("extension lookup")
            .is_none()
    );
    cleanup(&root);
}

#[test]
fn resolution_error_preserves_safe_extension_context() {
    let root = temporary_root("resolution-error-context");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let extension = StoredExtension {
        extension_id: "com.example.missing".to_owned(),
        kind: ExtensionKind::External,
        version: Some("1.0.0".to_owned()),
        install_path: Some(
            paths
                .app_data_root()
                .join("extensions/com.example.missing/1.0.0")
        ),
        package_digest: None
    };

    let (active, errors) = resolve_installed_extensions(&paths, &[extension], &[]);

    assert!(active.is_empty());
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].diagnostic_context, "com.example.missing");
    assert!(!errors[0].message.is_empty());
    cleanup(&root);
}

#[test]
fn manifest_rejects_obsolete_acp_protocol() {
    let root = temporary_root("acp-runtime");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("acp.nanika");
    create_package_definition_with_runtime(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "acp",
            "protocolVersion": 1
        }))
    );

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("obsolete ACP package must not install");
    assert!(error.to_string().contains("unknown variant `acp`"));
    cleanup(&root);
}

#[test]
fn manifest_preserves_nanika_protocol_version() {
    let root = temporary_root("nanika-runtime");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("nanika.nanika");
    create_package_definition_with_runtime(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        }))
    );

    let installed = install_package(&package, &paths, &store, &[]).expect("install Nanika package");

    assert_eq!(
        installed.protocol,
        ExtensionProtocol::Nanika {
            protocol_version: 1
        }
    );
    cleanup(&root);
}

#[test]
fn manifest_preserves_valid_command_contributions() {
    let root = temporary_root("command-contributions");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("commands.nanika");
    create_package_definition_with_runtime_and_contributions(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        })),
        Some(serde_json::json!({
            "rootSearch": {"mode": "query"},
            "commands": [{
                "command": "example.open",
                "action": nanika_protocol::Action::primary(nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Run"),
                "title": "Open Example",
                "description": "Open the example view.",
                "keywords": ["sample"]
            }]
        }))
    );

    let installed = install_package(&package, &paths, &store, &[]).expect("install package");

    assert!(installed.contributes.root_search.is_some());
    assert_eq!(installed.contributes.commands.len(), 1);
    assert_eq!(installed.contributes.commands[0].command, "example.open");
    cleanup(&root);
}

#[test]
fn manifest_preserves_valid_view_contributions() {
    let root = temporary_root("view-contributions");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("views.nanika");
    create_package_definition_with_runtime_and_contributions(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        })),
        Some(serde_json::json!({
            "views": [{
                "id": "example.browser",
                "title": "Example Browser",
                "description": "Browse examples.",
                "keywords": ["sample"]
            }]
        }))
    );

    let installed = install_package(&package, &paths, &store, &[]).expect("install package");

    assert!(installed.contributes.commands.is_empty());
    assert_eq!(installed.contributes.views.len(), 1);
    assert_eq!(installed.contributes.views[0].id, "example.browser");
    cleanup(&root);
}

#[test]
fn manifest_preserves_valid_configuration_contributions() {
    let root = temporary_root("configuration-contributions");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("configuration.nanika");
    create_package_definition_with_runtime_and_contributions(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        })),
        Some(serde_json::json!({
            "configuration": {
                "title": "Example",
                "properties": {
                    "example.enabled": {
                        "type": "boolean",
                        "title": "Enabled",
                        "persistence": "beforeApply", "default": true
                    }
                }
            }
        }))
    );

    let installed = install_package(&package, &paths, &store, &[]).expect("install package");
    let contribution = installed
        .contributes
        .configuration
        .expect("configuration contribution");
    assert_eq!(contribution.defaults()["example.enabled"], true);
    cleanup(&root);
}

#[test]
fn manifest_rejects_configuration_defaults_outside_the_declared_schema() {
    let root = temporary_root("invalid-configuration-default");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("configuration.nanika");
    create_package_definition_with_runtime_and_contributions(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        })),
        Some(serde_json::json!({
            "configuration": {
                "title": "Example",
                "properties": {
                    "example.count": {
                        "type": "integer",
                        "title": "Count",
                        "persistence": "beforeApply", "default": 0,
                        "minimum": 1,
                        "maximum": 10,
                        "multipleOf": 1
                    }
                }
            }
        }))
    );

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("invalid configuration default must fail installation");
    assert!(error.to_string().contains("invalid default"));
    cleanup(&root);
}

#[test]
fn manifest_rejects_acp_command_contributions() {
    let root = temporary_root("acp-command-contributions");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("acp-commands.nanika");
    create_package_definition_with_runtime_and_contributions(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "acp",
            "protocolVersion": 1
        })),
        Some(serde_json::json!({
            "commands": [{
                "command": "example.open",
                "action": nanika_protocol::Action::primary(nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Run"),
                "title": "Open Example",
                "description": "Open the example view."
            }]
        }))
    );

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("ACP command contributions must fail");

    assert!(error.to_string().contains("unknown variant `acp`"));
    cleanup(&root);
}

#[test]
fn manifest_rejects_ids_shared_by_commands_and_views() {
    let error = validate_extension_contributions(
        ExtensionProtocol::Nanika {
            protocol_version: 1
        },
        &ExtensionContributions {
            commands: vec![CommandContribution {
                action: nanika_protocol::Action::primary(
                    nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    "Run"
                ),
                command: "example.open".to_owned(),
                title: "Open Example".to_owned().into(),
                description: "Open the example.".to_owned().into(),
                category: None,
                keywords: Vec::new(),
                icon: None
            }],
            views: vec![ViewContribution {
                id: "example.open".to_owned(),
                title: "Example".to_owned().into(),
                description: "Browse examples.".to_owned().into(),
                category: None,
                keywords: Vec::new(),
                icon: None
            }],
            ..ExtensionContributions::default()
        }
    )
    .expect_err("contribution IDs must be unique");
    assert!(
        error
            .to_string()
            .contains("unique across commands and views")
    );
}

#[test]
fn manifest_requires_runtime_protocol() {
    let root = temporary_root("missing-runtime");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("missing-runtime.nanika");
    create_package_definition_with_runtime(&package, false, &[], "1.2.3", false, false, 1, None);

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("manifest without a runtime must fail");

    assert!(error.to_string().contains("missing field `runtime`"));
    cleanup(&root);
}

#[test]
fn manifest_rejects_unsupported_acp_protocol_version() {
    let root = temporary_root("unsupported-acp-runtime");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("acp.nanika");
    create_package_definition_with_runtime(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        1,
        Some(serde_json::json!({
            "protocol": "acp",
            "protocolVersion": 2
        }))
    );

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("unsupported ACP protocol version must fail");

    assert!(error.to_string().contains("unknown variant `acp`"));
    cleanup(&root);
}

#[test]
fn unsupported_manifest_version_is_rejected() {
    let root = temporary_root("unsupported-manifest");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("unsupported.nanika");
    create_package_definition_with_runtime(
        &package,
        false,
        &[],
        "1.2.3",
        false,
        false,
        2,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        }))
    );

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("unsupported manifest version must fail");

    assert!(error.to_string().contains("unsupported manifest format"));
    cleanup(&root);
}

#[test]
fn package_rejects_path_traversal() {
    let root = temporary_root("traversal");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("traversal.nanika");
    create_package(&package, true);

    assert!(install_package(&package, &paths, &store, &[]).is_err());
    assert!(!root.join("escape.txt").exists());
    cleanup(&root);
}

#[test]
fn enablement_rejects_unknown_extensions_without_changing_config() {
    let root = temporary_root("unknown-enablement");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");

    let error = set_extension_enabled("com.example.missing", false, &paths, &store)
        .expect_err("unknown extension should fail");

    assert!(error.to_string().contains("not installed"));
    assert!(
        ExtensionRegistryConfig::load(&store)
            .unwrap()
            .extensions
            .is_empty()
    );
    cleanup(&root);
}

#[test]
fn same_version_update_repairs_content_and_preserves_disablement() {
    let root = temporary_root("repair-disabled");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    let installed = install_package(&package, &paths, &store, &[]).expect("install package");
    set_extension_enabled("com.example.extension", false, &paths, &store)
        .expect("disable extension");
    std::fs::write(&installed.program, "corrupt").expect("corrupt installed executable");

    let repaired = install_package(&package, &paths, &store, &[]).expect("repair package");

    assert_eq!(
        std::fs::read(&repaired.program).expect("repaired executable"),
        b"fixture"
    );
    let database = HostDatabase::open(paths.host_database()).expect("database");
    assert!(
        !ExtensionRegistryConfig::load(&store)
            .expect("registry")
            .is_enabled("com.example.extension")
    );
    drop(database);
    cleanup(&root);
}

#[test]
fn removal_preflights_registry_before_mutating_artifacts_or_storage() {
    let root = temporary_root("remove-preflight");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    let installed = install_package(&package, &paths, &store, &[]).expect("install package");
    std::fs::remove_file(store.extensions_file()).expect("remove registry fixture");
    std::fs::create_dir(store.extensions_file()).expect("unwritable registry fixture");

    assert!(remove_extension("com.example.extension", &paths, &store).is_err());
    assert!(installed.program.is_file());
    assert!(
        HostDatabase::open(paths.host_database())
            .expect("database")
            .extension("com.example.extension")
            .expect("extension lookup")
            .is_some()
    );
    cleanup(&root);
}

#[test]
fn unresolved_manifest_dependencies_are_rejected_explicitly() {
    let root = temporary_root("dependencies");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("dependency.nanika");
    create_package_with_dependencies(&package, false, &["com.example.required"]);

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("unsupported dependencies should fail");
    assert!(error.to_string().contains("dependency resolver"));
    cleanup(&root);
}

#[test]
fn install_and_update_enforce_existence_and_version_direction() {
    let root = temporary_root("operation-semantics");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package_definition(&package, false, &[], "1.2.3", false, false);

    assert!(update_package(&package, &paths, &store, &[]).is_err());
    install_package(&package, &paths, &store, &[]).expect("initial install");

    create_package_definition(&package, false, &[], "1.0.0", false, false);
    let downgrade = update_package(&package, &paths, &store, &[]).expect_err("downgrade must fail");
    assert!(downgrade.to_string().contains("cannot downgrade"));

    create_package_definition(&package, false, &[], "2.0.0", false, false);
    let reinstall = install_package(&package, &paths, &store, &[])
        .expect_err("install must not replace a different version");
    assert!(reinstall.to_string().contains("use update"));
    let updated = update_package(&package, &paths, &store, &[]).expect("newer update");
    assert!(updated.program.to_string_lossy().contains("2.0.0"));
    cleanup(&root);
}

#[test]
fn manifest_rejects_unknown_fields() {
    let root = temporary_root("unknown-manifest-field");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("unknown.nanika");
    create_package_definition(&package, false, &[], "1.2.3", true, false);

    let error =
        install_package(&package, &paths, &store, &[]).expect_err("unknown field must fail");
    assert!(error.to_string().contains("unknown field"));
    cleanup(&root);
}

#[cfg(windows)]
#[test]
fn package_rejects_unicode_filesystem_collisions() {
    let root = temporary_root("unicode-collision");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("collision.nanika");
    create_package_definition(&package, false, &[], "1.2.3", false, true);

    let error = install_package(&package, &paths, &store, &[]).expect_err("collision must fail");
    assert!(error.to_string().contains("colliding paths"));
    cleanup(&root);
}

#[test]
fn interrupted_same_version_replacement_fails_without_mutation() {
    let root = temporary_root("replacement-recovery");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    install_package(&package, &paths, &store, &[]).expect("install package");
    let database = HostDatabase::open(paths.host_database()).expect("database");
    let installed = database
        .extension("com.example.extension")
        .expect("extension lookup")
        .expect("extension row");
    let version_root = installed.install_path.as_ref().expect("install path");
    let extension_root = version_root.parent().expect("extension root");
    let backup_name = ".replaced-1.2.3-interrupted";
    std::fs::rename(version_root, extension_root.join(backup_name)).expect("interrupt replacement");
    std::fs::write(
        paths
            .app_data_root()
            .join("extensions")
            .join(".package-transaction.json"),
        serde_json::to_vec(&serde_json::json!({
            "operation": "replace",
            "extensionId": "com.example.extension",
            "version": "1.2.3",
            "backupName": backup_name
        }))
        .expect("journal")
    )
    .expect("write journal");
    let records = database.load_extensions().expect("extension records");

    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);

    assert!(active.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("explicit repair"));
    assert!(!version_root.exists());
    assert!(extension_root.join(backup_name).is_dir());
    assert!(
        paths
            .app_data_root()
            .join("extensions")
            .join(".package-transaction.json")
            .exists()
    );
    drop(database);
    cleanup(&root);
}

#[test]
fn interrupted_removal_fails_without_mutation() {
    let root = temporary_root("removal-recovery");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    install_package(&package, &paths, &store, &[]).expect("install package");
    let database = HostDatabase::open(paths.host_database()).expect("database");
    let installed = database
        .extension("com.example.extension")
        .expect("extension lookup")
        .expect("extension row");
    let version_root = installed.install_path.as_ref().expect("install path");
    let extension_root = version_root.parent().expect("extension root");
    let extensions_root = extension_root.parent().expect("extensions root");
    let backup_name = ".removed-com.example.extension-interrupted";
    std::fs::rename(extension_root, extensions_root.join(backup_name)).expect("interrupt removal");
    std::fs::write(
        extensions_root.join(".package-transaction.json"),
        serde_json::to_vec(&serde_json::json!({
            "operation": "remove",
            "extensionId": "com.example.extension",
            "version": null,
            "backupName": backup_name
        }))
        .expect("journal")
    )
    .expect("write journal");
    let records = database.load_extensions().expect("extension records");

    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);

    assert!(active.is_empty());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("explicit repair"));
    assert!(!extension_root.exists());
    assert!(extensions_root.join(backup_name).is_dir());
    assert!(extensions_root.join(".package-transaction.json").exists());
    drop(database);
    cleanup(&root);
}

fn create_package(path: &std::path::Path, traversal: bool) {
    create_package_with_dependencies(path, traversal, &[]);
}

fn create_package_with_dependencies(
    path: &std::path::Path,
    traversal: bool,
    dependencies: &[&str]
) {
    create_package_definition(path, traversal, dependencies, "1.2.3", false, false);
}

fn create_package_definition(
    path: &std::path::Path,
    traversal: bool,
    dependencies: &[&str],
    version: &str,
    unknown_field: bool,
    unicode_collision: bool
) {
    create_package_definition_with_runtime(
        path,
        traversal,
        dependencies,
        version,
        unknown_field,
        unicode_collision,
        1,
        Some(serde_json::json!({
            "protocol": "nanika",
            "protocolVersion": 1
        }))
    );
}

#[allow(clippy::too_many_arguments)]
fn create_package_definition_with_runtime(
    path: &std::path::Path,
    traversal: bool,
    dependencies: &[&str],
    version: &str,
    unknown_field: bool,
    unicode_collision: bool,
    manifest_version: u32,
    runtime: Option<serde_json::Value>
) {
    create_package_definition_with_runtime_and_contributions(
        path,
        traversal,
        dependencies,
        version,
        unknown_field,
        unicode_collision,
        manifest_version,
        runtime,
        None
    );
}

#[allow(clippy::too_many_arguments)]
fn create_package_definition_with_runtime_and_contributions(
    path: &std::path::Path,
    traversal: bool,
    dependencies: &[&str],
    version: &str,
    unknown_field: bool,
    unicode_collision: bool,
    manifest_version: u32,
    runtime: Option<serde_json::Value>,
    contributions: Option<serde_json::Value>
) {
    std::fs::create_dir_all(path.parent().expect("package parent")).expect("create parent");
    let file = std::fs::File::create(path).expect("create package");
    let mut archive = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    let target = if cfg!(windows) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    };
    let entrypoint = format!("bin/{target}/example{}", std::env::consts::EXE_SUFFIX);
    let mut manifest = serde_json::json!({
        "format": "nanika-extension",
        "name": "Test Extension", "icon": "assets/icon.png",
        "manifestVersion": manifest_version,
        "id": "com.example.extension",
        "version": version,
        "hostApi": "^0.1",
        "targets": {
            (target): { "entrypoint": entrypoint.clone() }
        },
        "permissions": ["process.launch"],
        "dependencies": dependencies
    });
    if let Some(runtime) = runtime {
        manifest["runtime"] = runtime;
    }
    if let Some(contributions) = contributions {
        manifest["contributes"] = contributions;
    }
    if unknown_field {
        manifest["dependecies"] = serde_json::json!(["com.example.required"]);
    }
    archive
        .start_file("manifest.jsonc", options)
        .expect("start manifest");
    archive
        .write_all(
            serde_json::to_string_pretty(&manifest)
                .expect("manifest")
                .as_bytes()
        )
        .expect("write manifest");
    archive
        .start_file(&entrypoint, options)
        .expect("start entrypoint");
    archive.write_all(b"fixture").expect("write entrypoint");
    if unicode_collision {
        archive
            .start_file("resources/Ä.txt", options)
            .expect("start first collision entry");
        archive.write_all(b"first").expect("write first collision");
        archive
            .start_file("resources/ä.txt", options)
            .expect("start second collision entry");
        archive
            .write_all(b"second")
            .expect("write second collision");
    }
    if traversal {
        archive
            .start_file("../escape.txt", options)
            .expect("start traversal");
        archive.write_all(b"escape").expect("write traversal");
    }
    archive.finish().expect("finish package");
}

fn temporary_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "nanika-extension-package-{name}-{}",
        std::process::id()
    ))
}

fn cleanup(root: &std::path::Path) {
    let _ = std::fs::remove_dir_all(root);
}

mod activation {
    use nanika_extension_package::{ExtensionActivation, parse_extension_manifest};

    #[test]
    fn activation_is_explicit_and_rejects_dynamic_or_acp_on_demand() {
        let mut manifest = serde_json::json!({
            "format": "nanika-extension", "name": "Test Extension", "icon": "assets/icon.png",
            "manifestVersion": 1,
            "id": "test.extension", "version": "0.1.0", "hostApi": "^0.1",
            "targets": { "x86_64-pc-windows-msvc": { "entrypoint": "bin/x86_64-pc-windows-msvc/test.exe" } },
            "runtime": { "protocol": "nanika", "protocolVersion": 1 },
            "contributes": { "commands": [{ "command": "test", "action": nanika_protocol::Action::primary(nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Run"), "title": "Test", "description": "Test command" }] }
        });
        assert_eq!(
            parse_extension_manifest(&manifest.to_string())
                .unwrap()
                .activation,
            ExtensionActivation::Startup
        );
        manifest["activation"] = "onDemand".into();
        assert_eq!(
            parse_extension_manifest(&manifest.to_string())
                .unwrap()
                .activation,
            ExtensionActivation::OnDemand
        );
        manifest["contributes"]["rootSearch"] = serde_json::json!({"mode":"query"});
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
        manifest["contributes"]
            .as_object_mut()
            .unwrap()
            .remove("rootSearch");
        manifest["runtime"]["protocol"] = "acp".into();
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
        manifest["activation"] = "unknown".into();
        assert!(parse_extension_manifest(&manifest.to_string()).is_err());
    }
}

mod presentation {
    use nanika_extension_package::parse_extension_manifest;

    #[test]
    fn presentation_metadata_is_required_bounded_and_host_rendered() {
        let baseline = serde_json::json!({
            "format": "nanika-extension", "manifestVersion": 1,
            "id": "example.tools", "name": "Example Tools", "icon": "assets/icon.png",
            "version": "0.1.0", "hostApi": "^0.1",
            "targets": { "x86_64-pc-windows-msvc": { "entrypoint": "bin/x86_64-pc-windows-msvc/tools.exe" } },
            "runtime": { "protocol": "nanika", "protocolVersion": 1 }
        });
        let parsed = parse_extension_manifest(&baseline.to_string()).unwrap();
        assert_eq!(parsed.name, "Example Tools".into());
        assert_eq!(parsed.icon, "assets/icon.png");
        for name in [
            String::new(),
            "  ".into(),
            "a".repeat(129),
            "Tools\n".into()
        ] {
            let mut invalid = baseline.clone();
            invalid["name"] = name.into();
            assert!(parse_extension_manifest(&invalid.to_string()).is_err());
        }
        for icon in ["https://example.com/icon.svg", "<svg/>", "unknown"] {
            let mut invalid = baseline.clone();
            invalid["icon"] = icon.into();
            assert!(parse_extension_manifest(&invalid.to_string()).is_err());
        }
        for key in ["name", "icon"] {
            let mut invalid = baseline.clone();
            invalid.as_object_mut().unwrap().remove(key);
            assert!(parse_extension_manifest(&invalid.to_string()).is_err());
        }
    }
}

#[test]
fn static_command_requires_valid_explicit_action_policy() {
    let command = serde_json::json!({
        "command": "system.empty", "title": "Empty", "description": "Empty system storage"
    });
    assert!(serde_json::from_value::<CommandContribution>(command.clone()).is_err());
    let mut action =
        nanika_protocol::Action::primary(nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Empty");
    action.style = nanika_protocol::ActionStyle::Destructive;
    action.confirmation_title = Some("Empty now?".into());
    let mut value = command;
    value["action"] = serde_json::to_value(&action).unwrap();
    let mut contributions = ExtensionContributions {
        commands: vec![serde_json::from_value(value).unwrap()],
        ..ExtensionContributions::default()
    };
    let protocol = ExtensionProtocol::Nanika {
        protocol_version: 1
    };
    assert!(validate_extension_contributions(protocol, &contributions).is_err());
    contributions.commands[0].action.allow_default_execution = false;
    validate_extension_contributions(protocol, &contributions).unwrap();
    contributions.commands[0].action.id = "wrong".to_owned();
    assert!(validate_extension_contributions(protocol, &contributions).is_err());
}

#[test]
fn configuration_contribution_counts_characters_not_utf8_bytes() {
    let manifest_128 = serde_json::json!({
        "format": "nanika-extension",
        "manifestVersion": 1,
        "id": "example.utf8",
        "name": "UTF8",
        "icon": "assets/icon.png",
        "version": "0.1.0",
        "hostApi": "^0.1",
        "targets": { "x86_64-pc-windows-msvc": { "entrypoint": "bin/x86_64-pc-windows-msvc/app.exe" } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1 },
        "contributes": {
            "configuration": {
                "title": "汉".repeat(128),
                "properties": {
                    "flag": {
                        "type": "boolean",
                        "title": "Flag",
                        "default": true,
                        "persistence": "beforeApply"
                    }
                }
            }
        }
    });
    assert!(parse_extension_manifest(&manifest_128.to_string()).is_ok());

    let mut manifest_129 = manifest_128;
    manifest_129["contributes"]["configuration"]["title"] = "汉".repeat(129).into();
    assert!(parse_extension_manifest(&manifest_129.to_string()).is_err());
}

#[test]
fn package_install_rejects_excessive_compression_ratio() {
    let root = temporary_root("zip-bomb-ratio");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("bomb.nanika");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();

    let payload_len = 2 * 1024 * 1024;
    let target = if cfg!(windows) {
        "x86_64-pc-windows-msvc"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    };
    let entrypoint = format!("bin/{target}/example{}", std::env::consts::EXE_SUFFIX);
    let manifest = serde_json::json!({
        "format": "nanika-extension",
        "name": "Bomb",
        "icon": "assets/icon.png",
        "manifestVersion": 1,
        "id": "com.example.bomb",
        "version": "1.0.0",
        "hostApi": "^0.1",
        "targets": { (target): { "entrypoint": entrypoint.clone() } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1 }
    });
    let file = std::fs::File::create(&package).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    archive.start_file("manifest.jsonc", options).unwrap();
    archive
        .write_all(serde_json::to_vec(&manifest).unwrap().as_slice())
        .unwrap();
    archive.start_file(&entrypoint, options).unwrap();
    archive.write_all(b"fixture").unwrap();
    archive.start_file("assets/bomb.bin", options).unwrap();
    archive.write_all(&vec![0_u8; payload_len]).unwrap();
    archive.finish().unwrap();

    let error = install_package(&package, &paths, &store, &[])
        .expect_err("excessive compression ratio must be rejected");
    assert!(
        error.to_string().contains("compression ratio limit"),
        "unexpected error: {error}"
    );
    cleanup(&root);
}

#[test]
fn repair_package_transaction_recovers_pre_and_post_commit_journals() {
    use nanika_extension_package::{PackageRepairOutcome, repair_package_transaction};

    let root = temporary_root("repair-transaction");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::NothingToRepair
    );

    let package = root.join("example.nanika");
    create_package(&package, false);
    install_package(&package, &paths, &store, &[]).expect("install package");

    let database = HostDatabase::open(paths.host_database()).expect("database");
    let installed = database
        .extension("com.example.extension")
        .unwrap()
        .unwrap();
    let version_root = installed.install_path.clone().unwrap();
    let extension_root = version_root.parent().unwrap().to_path_buf();
    let extensions_root = extension_root.parent().unwrap().to_path_buf();
    let journal_path = extensions_root.join(".package-transaction.json");

    // 1. Pre-commit interrupted replace: version moved to backup, not replaced yet -> RolledBack.
    let backup_replace = ".replaced-1.2.3-pre";
    std::fs::rename(&version_root, extension_root.join(backup_replace)).unwrap();
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "replace",
            "extensionId": "com.example.extension",
            "version": "1.2.3",
            "backupName": backup_replace
        }))
        .unwrap()
    )
    .unwrap();
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::RolledBack
    );
    assert!(version_root.is_dir());
    assert!(!journal_path.exists());
    let records = database.load_extensions().unwrap();
    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);
    assert!(errors.is_empty());
    assert_eq!(active.len(), 1);

    // 2. Post-commit replace journal with leftover backup -> CompletedCommitted.
    let backup_post = ".replaced-1.2.3-post";
    std::fs::create_dir_all(extension_root.join(backup_post)).unwrap();
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "replace",
            "extensionId": "com.example.extension",
            "version": "1.2.3",
            "backupName": backup_post
        }))
        .unwrap()
    )
    .unwrap();
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::CompletedCommitted
    );
    assert!(!extension_root.join(backup_post).exists());
    assert!(!journal_path.exists());

    // 3. Pre-commit interrupted remove: directory moved to backup, DB row still exists -> RolledBack.
    let backup_remove = ".removed-com.example.extension-pre";
    std::fs::rename(&extension_root, extensions_root.join(backup_remove)).unwrap();
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "remove",
            "extensionId": "com.example.extension",
            "version": null,
            "backupName": backup_remove
        }))
        .unwrap()
    )
    .unwrap();
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::RolledBack
    );
    assert!(extension_root.is_dir());
    assert!(!journal_path.exists());

    // 4. Post-commit remove: DB row deleted, backup + journal left over -> CompletedCommitted.
    assert!(
        database
            .remove_external_extension("com.example.extension")
            .unwrap()
    );
    let backup_remove_post = ".removed-com.example.extension-post";
    std::fs::rename(&extension_root, extensions_root.join(backup_remove_post)).unwrap();
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "remove",
            "extensionId": "com.example.extension",
            "version": null,
            "backupName": backup_remove_post
        }))
        .unwrap()
    )
    .unwrap();
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::CompletedCommitted
    );
    assert!(!extensions_root.join(backup_remove_post).exists());
    assert!(!journal_path.exists());
    let records = database.load_extensions().unwrap();
    let (active, errors) = resolve_installed_extensions(&paths, &records, &[]);
    assert!(errors.is_empty());
    assert!(active.is_empty());
    drop(database);
    cleanup(&root);
}

#[test]
fn manifest_runtime_rejects_unknown_fields() {
    let manifest = serde_json::json!({
        "format": "nanika-extension",
        "manifestVersion": 1,
        "id": "example.unknown-runtime-field",
        "name": "Example",
        "icon": "assets/icon.png",
        "version": "0.1.0",
        "hostApi": "^0.1",
        "targets": { "x86_64-pc-windows-msvc": { "entrypoint": "bin/x86_64-pc-windows-msvc/app.exe" } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1, "unexpected": true }
    })
    .to_string();
    let error = parse_extension_manifest(&manifest).expect_err("unknown runtime field must fail");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn forged_package_transaction_backup_names_and_symlinks_are_rejected() {
    use nanika_extension_package::repair_package_transaction;

    let root = temporary_root("repair-security");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    install_package(&package, &paths, &store, &[]).expect("install package");

    let extensions_root = paths.app_data_root().join("extensions");
    let other_extension_dir = extensions_root.join("com.other.extension");
    std::fs::create_dir_all(&other_extension_dir).unwrap();
    std::fs::write(other_extension_dir.join("keep.txt"), b"keep").unwrap();
    let journal_path = extensions_root.join(".package-transaction.json");

    // 1. Forged removal backupName pointing to another extension ID must be rejected.
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "remove",
            "extensionId": "com.example.extension",
            "version": null,
            "backupName": "com.other.extension"
        }))
        .unwrap()
    )
    .unwrap();
    let err = repair_package_transaction(&paths, &store).unwrap_err();
    assert!(err.to_string().contains("invalid backup name"), "{err}");
    assert!(other_extension_dir.join("keep.txt").is_file());

    // 2. Forged replacement backupName pointing to another version must be rejected.
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "replace",
            "extensionId": "com.example.extension",
            "version": "1.2.3",
            "backupName": "1.0.0"
        }))
        .unwrap()
    )
    .unwrap();
    let err = repair_package_transaction(&paths, &store).unwrap_err();
    assert!(err.to_string().contains("invalid backup name"), "{err}");

    // 3. Symlinked backup_root must be rejected without following outside extensions_root.
    #[cfg(unix)]
    {
        let outside = root.join("outside-secret");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"secret").unwrap();
        let symlink_backup = extensions_root.join(".removed-com.example.extension-symlink");
        std::os::unix::fs::symlink(&outside, &symlink_backup).unwrap();
        std::fs::write(
            &journal_path,
            serde_json::to_vec(&serde_json::json!({
                "operation": "remove",
                "extensionId": "com.example.extension",
                "version": null,
                "backupName": ".removed-com.example.extension-symlink"
            }))
            .unwrap()
        )
        .unwrap();
        assert!(repair_package_transaction(&paths, &store).is_err());
        assert!(outside.join("secret.txt").is_file());

        // 4. Symlinked transaction journal itself must be rejected.
        let outside_journal = root.join("outside-journal.json");
        std::fs::write(
            &outside_journal,
            serde_json::to_vec(&serde_json::json!({
                "operation": "remove",
                "extensionId": "com.example.extension",
                "version": null,
                "backupName": ".removed-com.example.extension-pre"
            }))
            .unwrap()
        )
        .unwrap();
        std::fs::remove_file(&journal_path).unwrap();
        std::os::unix::fs::symlink(&outside_journal, &journal_path).unwrap();
        assert!(repair_package_transaction(&paths, &store).is_err());
    }
    cleanup(&root);
}

#[test]
fn repair_removal_restores_disabled_state_and_rejects_inconsistent_directories() {
    use nanika_extension_package::{
        PackageRepairOutcome, repair_package_transaction, set_extension_enabled
    };

    let root = temporary_root("repair-removal-state");
    cleanup(&root);
    let paths = NanikaPaths::from_roots(root.join("data"), root.join("cache"));
    let store = ConfigStore::open(paths.app_data_root()).expect("store");
    let package = root.join("example.nanika");
    create_package(&package, false);
    install_package(&package, &paths, &store, &[]).expect("install package");
    set_extension_enabled("com.example.extension", false, &paths, &store).expect("disable");

    let extensions_root = paths.app_data_root().join("extensions");
    let extension_root = extensions_root.join("com.example.extension");
    let backup_remove = ".removed-com.example.extension-pre";
    let backup_root = extensions_root.join(backup_remove);
    let journal_path = extensions_root.join(".package-transaction.json");

    // Simulate crash during removal after registry cleared the disabled flag and directory moved.
    std::fs::rename(&extension_root, &backup_root).unwrap();
    let mut reg = nanika_config::ExtensionRegistryTransaction::begin(&store).unwrap();
    reg.remove("com.example.extension");
    reg.save().unwrap();
    drop(reg);

    // First verify inconsistent state (both live and backup exist) fails and keeps the journal.
    std::fs::create_dir_all(&extension_root).unwrap();
    std::fs::write(
        &journal_path,
        serde_json::to_vec(&serde_json::json!({
            "operation": "remove",
            "extensionId": "com.example.extension",
            "version": null,
            "backupName": backup_remove,
            "previousEnabled": false
        }))
        .unwrap()
    )
    .unwrap();
    let error = repair_package_transaction(&paths, &store).unwrap_err();
    assert!(error.to_string().contains("inconsistent state"), "{error}");
    assert!(journal_path.is_file());

    // Remove the bogus empty live dir so rollback can restore backup and previous_enabled=false.
    std::fs::remove_dir_all(&extension_root).unwrap();
    assert_eq!(
        repair_package_transaction(&paths, &store).unwrap(),
        PackageRepairOutcome::RolledBack
    );
    assert!(extension_root.is_dir());
    assert!(!journal_path.exists());
    let loaded = nanika_config::ExtensionRegistryConfig::load(&store).unwrap();
    assert!(!loaded.is_enabled("com.example.extension"));
    cleanup(&root);
}
