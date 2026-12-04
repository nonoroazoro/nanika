use nanika_extension_package::{InstalledExtension, PreferredWindowSize, parse_extension_manifest};

#[test]
fn presets_are_validated_and_preserved_for_external_and_builtin_manifests() {
    for manifest in [
        include_str!("../../../apps/extensions/built-in/chat/manifest.jsonc"),
        include_str!("../../../apps/extensions/examples/localized/manifest.jsonc")
    ] {
        let mut value: serde_json::Value =
            jsonc_parser::parse_to_serde_value::<serde_json::Value>(manifest, &Default::default())
                .unwrap();
        value.as_object_mut().unwrap().remove("preferredWindowSize");
        assert_eq!(
            parse_extension_manifest(&value.to_string())
                .unwrap()
                .preferred_window_size,
            PreferredWindowSize::Compact
        );
        value["preferredWindowSize"] = serde_json::json!("expanded");
        let parsed = parse_extension_manifest(&value.to_string()).unwrap();
        assert_eq!(parsed.preferred_window_size, PreferredWindowSize::Expanded);
        for invalid in [
            serde_json::json!("fullscreen"),
            serde_json::json!({"width": 99999}),
            serde_json::Value::Null
        ] {
            value["preferredWindowSize"] = invalid;
            assert!(parse_extension_manifest(&value.to_string()).is_err());
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/extensions/examples/localized");
    let mut parsed = parse_extension_manifest(include_str!(
        "../../../apps/extensions/examples/localized/manifest.jsonc"
    ))
    .unwrap();
    parsed.preferred_window_size = PreferredWindowSize::Expanded;
    let installed =
        InstalledExtension::from_manifest(parsed, root.join("fixture"), root, false).unwrap();
    assert_eq!(
        installed.preferred_window_size,
        PreferredWindowSize::Expanded
    );
}
