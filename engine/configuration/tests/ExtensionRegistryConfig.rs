use nanika_config::{ConfigStore, ExtensionRegistryConfig, ExtensionRegistryTransaction};

#[test]
fn registry_round_trips_enablement_in_the_config_tree() {
    let root = temporary_root("round-trip");
    let store = ConfigStore::open(root.join("config"), root.join("backups")).expect("store");
    let mut registry = ExtensionRegistryTransaction::begin(&store).expect("registry transaction");
    registry.set_enabled("com.example.extension", false);
    registry.save().expect("save registry");

    drop(registry);
    let loaded = ExtensionRegistryConfig::load(&store).expect("load registry");
    assert!(!loaded.is_enabled("com.example.extension"));
    assert!(loaded.is_enabled("nanika.script"));

    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn registry_updates_preserve_nested_comments_and_formatting() {
    let root = temporary_root("comments");
    let store = ConfigStore::open(root.join("config"), root.join("backups")).expect("store");
    std::fs::create_dir_all(store.config_root()).expect("create config root");
    std::fs::write(
        store.extensions_file(),
        r#"{
  "formatVersion": 1,
  "extensions": {
    // Keep this explanation.
    "com.example.extension": true,
    "com.example.unchanged": false,
  },
}
"#
    )
    .expect("registry fixture");
    let mut registry = ExtensionRegistryTransaction::begin(&store).expect("registry transaction");
    registry.set_enabled("com.example.extension", false);
    registry.save().expect("save registry");

    drop(registry);
    let saved = std::fs::read_to_string(store.extensions_file()).expect("saved registry");
    assert!(saved.contains("// Keep this explanation."));
    assert!(saved.contains("\"com.example.unchanged\": false"));
    assert!(saved.contains("\"com.example.extension\": false"));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn unreadable_registry_uses_defaults_without_replacing_the_path() {
    let root = temporary_root("strict-missing");
    let store = ConfigStore::open(root.join("config"), root.join("backups")).expect("store");
    std::fs::create_dir_all(store.extensions_file()).expect("registry directory fixture");

    assert_eq!(
        ExtensionRegistryConfig::load(&store).unwrap(),
        ExtensionRegistryConfig::default()
    );
    assert!(store.extensions_file().is_dir());
    std::fs::remove_dir_all(root).expect("cleanup");
}

fn temporary_root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "nanika-extension-registry-{name}-{}",
        std::process::id()
    ))
}

#[test]
fn invalid_enablement_allows_explicit_save_while_syntax_errors_preserve_the_file() {
    let root = temporary_root("invalid-options");
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
    let invalid_values = r#"{"formatVersion":1,"extensions":{"com.example.valid":false,"com.example.invalid":"wrong"}}"#;
    std::fs::create_dir_all(store.config_root()).unwrap();
    std::fs::write(store.extensions_file(), invalid_values).unwrap();
    let mut transaction = ExtensionRegistryTransaction::begin(&store).unwrap();
    assert!(!transaction.is_enabled("com.example.valid"));
    assert!(transaction.is_enabled("com.example.invalid"));
    assert_eq!(
        std::fs::read_to_string(store.extensions_file()).unwrap(),
        invalid_values
    );
    transaction.set_enabled("com.example.invalid", false);
    transaction.save().unwrap();
    assert!(
        !ExtensionRegistryConfig::load(&store)
            .unwrap()
            .is_enabled("com.example.invalid")
    );
    drop(transaction);

    let malformed = "{ malformed";
    std::fs::write(store.extensions_file(), malformed).unwrap();
    let mut transaction = ExtensionRegistryTransaction::begin(&store).unwrap();
    assert!(transaction.is_enabled("com.example.valid"));
    transaction.set_enabled("com.example.valid", false);
    assert!(transaction.save().is_err());
    assert_eq!(
        std::fs::read_to_string(store.extensions_file()).unwrap(),
        malformed
    );
    drop(transaction);
    std::fs::remove_dir_all(root).unwrap();
}
