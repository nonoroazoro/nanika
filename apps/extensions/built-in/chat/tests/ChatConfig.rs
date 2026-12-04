use nanika_extension_chat::{ChatConfig, Provider};
use nanika_protocol::ExtensionConfiguration;

#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn manifest_defaults_cover_all_providers_without_persisting_discovery_or_credentials() {
    let config = ChatConfig::from_configuration(&configuration::configuration()).unwrap();
    assert_eq!(
        config
            .providers
            .iter()
            .map(|entry| entry.provider)
            .collect::<Vec<_>>(),
        Provider::ALL
    );
    assert!(
        config
            .providers
            .iter()
            .all(|entry| entry.enabled && entry.executable.is_none())
    );
    let mut values = configuration::configuration().into_values();
    values.insert("chat.authToken".into(), "secret".into());
    assert!(ChatConfig::from_configuration(&ExtensionConfiguration::new(values)).is_err());
}

#[test]
fn overrides_preserve_exact_absolute_paths_even_when_disabled_or_unavailable() {
    let path = std::env::temp_dir().join("missing CLI 工具");
    let mut values = configuration::configuration().into_values();
    values.insert("chat.cursor.enabled".into(), false.into());
    values.insert(
        "chat.cursor.executable".into(),
        path.to_str().unwrap().into()
    );
    let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(values)).unwrap();
    let cursor = config
        .providers
        .iter()
        .find(|entry| entry.provider == Provider::Cursor)
        .unwrap();
    assert!(!cursor.enabled);
    assert_eq!(cursor.executable.as_ref(), Some(&path));
}

#[test]
fn malformed_partial_relative_and_oversized_preferences_are_rejected() {
    for value in [
        serde_json::json!(null),
        serde_json::json!(12),
        serde_json::json!("relative/cli"),
        serde_json::json!("~/.local/bin/cli"),
        serde_json::json!("a".repeat(4097)),
        serde_json::json!("/tmp/cli\0args")
    ] {
        let mut values = configuration::configuration().into_values();
        values.insert("chat.codex.executable".into(), value);
        assert!(ChatConfig::from_configuration(&ExtensionConfiguration::new(values)).is_err());
    }
    let mut values = configuration::configuration().into_values();
    values.insert("chat.claude.enabled".into(), "true".into());
    assert!(ChatConfig::from_configuration(&ExtensionConfiguration::new(values)).is_err());
    assert!(ChatConfig::from_configuration(&ExtensionConfiguration::default()).is_err());
}

#[test]
fn first_use_requires_explicit_folder_and_rejects_multiple_or_relative_folders() {
    assert!(
        ChatConfig::from_configuration(&configuration::configuration())
            .unwrap()
            .directory
            .is_none()
    );
    let folder = std::env::temp_dir().join("conversation workspace");
    let mut values = configuration::configuration().into_values();
    values.insert("chat.directory".into(), serde_json::json!([folder]));
    assert_eq!(
        ChatConfig::from_configuration(&ExtensionConfiguration::new(values.clone()))
            .unwrap()
            .directory,
        Some(folder.clone())
    );
    for invalid in [
        serde_json::json!([folder, folder]),
        serde_json::json!(["relative"]),
        serde_json::json!([""]),
        serde_json::json!(false)
    ] {
        values.insert("chat.directory".into(), invalid);
        assert!(
            ChatConfig::from_configuration(&ExtensionConfiguration::new(values.clone())).is_err()
        );
    }
}
