#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn ordinary_extension_process_initializes_applies_configuration_and_shuts_down() {
    let mut process =
        nanika_host::ExtensionProcess::spawn(env!("CARGO_BIN_EXE_nanika-extension-chat")).unwrap();
    process
        .initialize_with_configuration("initialize", configuration::configuration())
        .unwrap();
    process
        .apply_configuration("configure", configuration::configuration())
        .unwrap();
    process.refresh("refresh", 1).unwrap();
    process.shutdown().unwrap();
}
