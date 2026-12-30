use std::collections::BTreeMap;

use nanika_protocol::ExtensionConfiguration;

use crate::ApplicationConfig;

#[test]
fn parses_host_configuration() {
    let root = std::env::temp_dir().join("nanika-applications");
    let configuration = ExtensionConfiguration::new(BTreeMap::from([(
        "application.roots".to_owned(),
        serde_json::json!([root.clone()])
    )]));

    let config = ApplicationConfig::from_configuration(&configuration);

    assert_eq!(config.roots, vec![root.clone()]);
    assert!(config.exclusions.is_empty());
}

#[test]
fn ignores_relative_paths_without_losing_valid_roots() {
    let configuration = ExtensionConfiguration::new(BTreeMap::from([(
        "application.roots".to_owned(),
        serde_json::json!(["relative", std::env::temp_dir()])
    )]));

    assert_eq!(
        ApplicationConfig::from_configuration(&configuration).roots,
        vec![std::env::temp_dir()]
    );
}

#[test]
fn manifest_defaults_enable_builtin_sources_and_explicit_false_disables_one() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../manifest.jsonc")).unwrap();
    let mut values: BTreeMap<String, serde_json::Value> = manifest["contributes"]["configuration"]
        ["properties"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, property)| (key.clone(), property["default"].clone()))
        .collect();
    let config =
        ApplicationConfig::from_configuration(&ExtensionConfiguration::new(values.clone()));
    let expected: std::collections::BTreeSet<String> = values
        .iter()
        .filter(|(_, value)| **value == true)
        .map(|(key, _)| key.clone())
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(config.enabled_builtin_sources, expected);
    let key = expected.first().unwrap();
    values.insert(key.clone(), serde_json::json!(false));
    let disabled =
        ApplicationConfig::from_configuration(&ExtensionConfiguration::new(values.clone()));
    assert!(!disabled.enabled_builtin_sources.contains(key));
    assert_eq!(disabled.enabled_builtin_sources.len(), expected.len() - 1);
    values.insert(key.clone(), serde_json::json!("false"));
    assert_eq!(
        ApplicationConfig::from_configuration(&ExtensionConfiguration::new(values))
            .enabled_builtin_sources,
        expected
    );
}
