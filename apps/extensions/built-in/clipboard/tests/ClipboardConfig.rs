use std::collections::BTreeMap;

use nanika_protocol::ExtensionConfiguration;

use crate::ClipboardConfig;

#[test]
fn unlimited_disables_each_retention_limit_independently() {
    for (count, age) in [(None, None), (Some(50), None), (None, Some(7))] {
        let configuration = ExtensionConfiguration::new(BTreeMap::from([
            (
                "clipboard.syntaxHighlighting".to_owned(),
                serde_json::json!(true)
            ),
            (
                "clipboard.maxEntries".to_owned(),
                serde_json::json!({"unlimited":count.is_none(),"value":count.unwrap_or(50)})
            ),
            (
                "clipboard.maxAgeDays".to_owned(),
                serde_json::json!({"unlimited":age.is_none(),"value":age.unwrap_or(7)})
            )
        ]));
        let config = ClipboardConfig::from_configuration(&configuration);
        assert_eq!(config.max_entries, count);
        assert_eq!(config.max_age_days, age);
        assert_eq!(config.cutoff_millis(u64::MAX).is_none(), age.is_none());
    }
}

#[test]
fn missing_values_use_manifest_defaults() {
    let config = ClipboardConfig::from_configuration(&ExtensionConfiguration::default());
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../manifest.jsonc")).unwrap();
    let properties = &manifest["contributes"]["configuration"]["properties"];
    assert_eq!(
        config.syntax_highlighting,
        properties["clipboard.syntaxHighlighting"]["default"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(
        config.max_entries.unwrap(),
        properties["clipboard.maxEntries"]["default"]["value"]
            .as_u64()
            .unwrap() as u32
    );
    assert_eq!(
        config.max_age_days.unwrap(),
        properties["clipboard.maxAgeDays"]["default"]["value"]
            .as_u64()
            .unwrap() as u32
    );
}

#[test]
fn unlimited_does_not_bypass_remembered_limit_validation() {
    for value in [0, -1, 5001] {
        let configuration = ExtensionConfiguration::new(BTreeMap::from([
            (
                "clipboard.syntaxHighlighting".into(),
                serde_json::json!(true)
            ),
            (
                "clipboard.maxEntries".into(),
                serde_json::json!({"unlimited":true,"value":value})
            ),
            (
                "clipboard.maxAgeDays".into(),
                serde_json::json!({"unlimited":true,"value":7})
            )
        ]));
        let config = ClipboardConfig::from_configuration(&configuration);
        assert_eq!(config.max_entries, Some(50));
        assert_eq!(config.max_age_days, None);
    }
}
