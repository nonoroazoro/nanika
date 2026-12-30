use nanika_extension_chat::{ChatConfig, Provider};
use nanika_protocol::ExtensionConfiguration;

#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn manifest_defaults_cover_all_providers_without_persisting_discovery_or_credentials() {
    let config = ChatConfig::from_configuration(&configuration::configuration());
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
    assert_eq!(
        ChatConfig::from_configuration(&ExtensionConfiguration::new(values)),
        config
    );
}

#[test]
fn overrides_preserve_exact_absolute_paths_even_when_disabled_or_unavailable() {
    let path = std::env::temp_dir().join("missing CLI 工具");
    let mut values = configuration::configuration().into_values();
    values.insert("chat.antigravity.enabled".into(), false.into());
    values.insert(
        "chat.antigravity.executable".into(),
        path.to_str().unwrap().into()
    );
    let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(values));
    let antigravity = config
        .providers
        .iter()
        .find(|entry| entry.provider == Provider::Antigravity)
        .unwrap();
    assert!(!antigravity.enabled);
    assert_eq!(antigravity.executable.as_ref(), Some(&path));
}

#[test]
fn invalid_overrides_do_not_disable_chat_or_other_providers() {
    for value in [
        serde_json::json!(null),
        serde_json::json!(12),
        serde_json::json!("relative/cli"),
        serde_json::json!("~/.local/bin/cli"),
        serde_json::json!("a".repeat(4097)),
        serde_json::json!("/tmp/cli\0args"),
        serde_json::json!("/tmp/cli\nargs")
    ] {
        let mut values = configuration::configuration().into_values();
        values.insert("chat.codex.executable".into(), value);
        assert_eq!(
            ChatConfig::from_configuration(&ExtensionConfiguration::new(values)),
            ChatConfig::from_configuration(&configuration::configuration())
        );
    }
    let mut values = configuration::configuration().into_values();
    values.insert("chat.claude.enabled".into(), "true".into());
    assert_eq!(
        ChatConfig::from_configuration(&ExtensionConfiguration::new(values)),
        ChatConfig::from_configuration(&configuration::configuration())
    );
    assert_eq!(
        ChatConfig::from_configuration(&ExtensionConfiguration::default()),
        ChatConfig::from_configuration(&configuration::configuration())
    );
}

#[test]
fn first_use_requires_explicit_folder_and_ignores_multiple_or_relative_folders() {
    assert!(
        ChatConfig::from_configuration(&configuration::configuration())
            .directory
            .is_none()
    );
    let folder = std::env::temp_dir().join("conversation workspace");
    let mut values = configuration::configuration().into_values();
    values.insert("chat.directory".into(), serde_json::json!([folder]));
    assert_eq!(
        ChatConfig::from_configuration(&ExtensionConfiguration::new(values.clone())).directory,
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
            ChatConfig::from_configuration(&ExtensionConfiguration::new(values.clone()))
                .directory
                .is_none()
        );
    }
}

#[test]
fn proxy_preference_accepts_supported_urls_and_ignores_malformed_values() {
    for (raw, expected) in [
        ("", None),
        ("   ", None),
        ("http://127.0.0.1:8888", Some("http://127.0.0.1:8888")),
        (
            "  https://user:pass@proxy.local:8443/  ",
            Some("https://user:pass@proxy.local:8443/")
        ),
        ("HTTPS://127.0.0.1:8888", Some("HTTPS://127.0.0.1:8888")),
        ("socks5://127.0.0.1:1080", Some("socks5://127.0.0.1:1080")),
        ("socks5h://[::1]:1080", Some("socks5h://[::1]:1080"))
    ] {
        let mut values = configuration::configuration().into_values();
        values.insert("chat.antigravity.proxy".into(), raw.into());
        let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(values));
        let entry = config
            .providers
            .iter()
            .find(|item| item.provider == Provider::Antigravity)
            .unwrap();
        assert_eq!(entry.proxy.as_deref(), expected);
    }

    for invalid in [
        serde_json::json!(123),
        serde_json::json!("127.0.0.1:8888"),
        serde_json::json!("ftp://127.0.0.1:8888"),
        serde_json::json!("http://"),
        serde_json::json!("http://[::1"),
        serde_json::json!("http://[::1]extra"),
        serde_json::json!("http://a@b@127.0.0.1:8888"),
        serde_json::json!("http://127.0.0.1:notaport"),
        serde_json::json!("http://127.0.0.1:99999"),
        serde_json::json!("http://127.0.0.1:"),
        serde_json::json!("http://bad$host:8888"),
        serde_json::json!("http://bad proxy:8888"),
        serde_json::json!(format!("http://{}", "a".repeat(2_049)))
    ] {
        let mut values = configuration::configuration().into_values();
        values.insert("chat.claude.proxy".into(), invalid.clone());
        values.insert("chat.proxy".into(), "http://localhost:8080".into());
        let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(values));
        assert_eq!(
            config.effective_proxy(Provider::Claude),
            Some("http://localhost:8080")
        );
        let mut global = configuration::configuration().into_values();
        global.insert("chat.proxy".into(), invalid);
        global.insert("chat.codex.proxy".into(), "socks5://localhost:1080".into());
        let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(global));
        assert!(config.effective_proxy(Provider::Claude).is_none());
        assert_eq!(
            config.effective_proxy(Provider::Codex),
            Some("socks5://localhost:1080")
        );
    }
}

#[test]
fn global_proxy_serves_as_fallback_behind_agent_specific_override() {
    let mut values = configuration::configuration().into_values();
    values.insert("chat.proxy".into(), "http://127.0.0.1:7890".into());
    values.insert("chat.codex.proxy".into(), "socks5://127.0.0.1:1080".into());
    values.insert("chat.claude.enabled".into(), false.into());
    let config = ChatConfig::from_configuration(&ExtensionConfiguration::new(values));
    assert_eq!(config.proxy.as_deref(), Some("http://127.0.0.1:7890"));
    assert_eq!(
        config.effective_proxy(Provider::Codex),
        Some("socks5://127.0.0.1:1080")
    );
    assert_eq!(
        config.effective_proxy(Provider::Antigravity),
        Some("http://127.0.0.1:7890")
    );
    assert_eq!(
        config
            .resolved_provider_settings(Provider::Antigravity)
            .and_then(|settings| settings.proxy),
        Some("http://127.0.0.1:7890".to_owned())
    );
    assert!(
        config
            .resolved_provider_settings(Provider::Claude)
            .is_none()
    );
}
