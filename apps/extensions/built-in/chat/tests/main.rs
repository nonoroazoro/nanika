#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn ordinary_extension_process_initializes_applies_configuration_and_shuts_down() {
    let root = std::env::temp_dir().join(format!("nanika-chat-main-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data_root = root.join("data");
    let cache_root = root.join("cache");
    std::fs::create_dir_all(&data_root).unwrap();
    std::fs::create_dir_all(&cache_root).unwrap();

    let mut process = nanika_host::ProtocolSession::spawn_with(
        env!("CARGO_BIN_EXE_nanika-extension-chat"),
        [
            format!("--data-root={}", data_root.display()).into(),
            format!("--cache-root={}", cache_root.display()).into()
        ],
        nanika_host::ExtensionLimits::default()
    )
    .unwrap();
    let mut values = configuration::configuration().into_values();
    values.insert("chat.codex.executable".into(), "codex".into());
    values.insert("chat.proxy".into(), "malformed".into());
    values.insert("chat.claude.enabled".into(), false.into());
    values.insert("chat.claude.proxy".into(), "http://".into());
    let invalid = nanika_protocol::ExtensionConfiguration::new(values);
    process
        .initialize_with_configuration("initialize", invalid.clone())
        .unwrap();
    process.apply_configuration("configure", invalid).unwrap();
    process.refresh("refresh", 1).unwrap();
    process.shutdown().unwrap();

    let _ = std::fs::remove_dir_all(&root);
}
