use nanika_extension_package::ConfigurationContribution;
use nanika_platform::TargetPlatform;
use serde_json::json;

#[test]
fn platform_visibility_filters_presentation_without_changing_defaults() {
    let contribution: ConfigurationContribution = serde_json::from_value(json!({
        "title": "Platform settings",
        "properties": {
            "common": {"type": "boolean", "title": "Common", "persistence": "beforeApply", "default": true},
            "windows": {"type": "boolean", "title": "Windows", "persistence": "beforeApply", "default": false, "platforms": ["windows"], "order": 20},
            "macos": {"type": "boolean", "title": "macOS", "persistence": "beforeApply", "default": false, "platforms": ["macos"], "order": 10}
        }
    })).unwrap();
    contribution.validate().unwrap();
    for platform in [TargetPlatform::Windows, TargetPlatform::Macos] {
        assert_eq!(serde_json::to_value(platform).unwrap(), platform.as_str());
        let visible = contribution.for_platform(platform);
        assert_eq!(visible.properties.len(), 2);
        assert!(visible.properties.contains_key("common"));
        assert!(visible.properties.contains_key(platform.as_str()));
        visible.validate().unwrap();
    }
    assert_eq!(contribution.defaults().len(), 3);
}

#[test]
fn rejects_duplicate_and_excessive_platforms() {
    for platforms in [
        json!(["windows", "windows"]),
        json!(["macos", "macos"]),
        json!(["windows", "macos", "windows"])
    ] {
        let contribution: ConfigurationContribution = serde_json::from_value(json!({
            "title": "Platform settings",
            "properties": {"enabled": {"type": "boolean", "title": "Enabled", "persistence": "beforeApply", "default": true, "platforms": platforms}}
        })).unwrap();
        assert!(contribution.validate().is_err());
    }
}

#[test]
fn settings_actions_are_explicit_operations_outside_configuration_values() {
    let mut contribution: ConfigurationContribution = serde_json::from_value(json!({
        "title": "Operations", "properties": {},
        "actions": [{
            "description": "Delete stored data.",
            "action": { "id": "reset", "title": "Reset", "style": "destructive",
                "enabled": true, "allow_default_execution": false,
                "confirmation_title": "Reset all data?", "group": {"id":"danger-zone","title":"Danger zone"} }
        }]
    }))
    .unwrap();
    contribution.validate().unwrap();
    assert!(contribution.defaults().is_empty());
    contribution.validate_values(&Default::default()).unwrap();
    let valid = contribution.actions[0].clone();
    contribution.actions[0].action.confirmation_title = None;
    assert!(contribution.validate().is_err());
    contribution.actions[0] = valid.clone();
    contribution.actions[0].action.allow_default_execution = true;
    assert!(contribution.validate().is_err());
    contribution.actions[0] = valid.clone();
    contribution.actions.push(valid);
    assert!(contribution.validate().is_err());
}

#[test]
fn quick_menu_requires_bounded_unique_references_to_boolean_settings_or_actions() {
    let base = json!({
        "title": "Fixture", "properties": {
            "enabled": {"type": "boolean", "title": "Enabled", "persistence": "afterApply", "default": true},
            "limit": {"type": "integer", "title": "Limit", "persistence": "beforeApply", "default": 1, "minimum": 1, "maximum": 10, "multipleOf": 1}
        },
        "actions": [{"description": "Delete data.", "action": {"id": "clear", "title": "Clear", "style": "destructive", "enabled": true, "allow_default_execution": false, "confirmation_title": "Clear all?"}}],
        "quickMenu": [
            {"id": "appearance", "title": "Appearance", "items": [{"kind": "toggle", "key": "enabled"}]},
            {"id": "danger", "title": "Danger zone", "items": [{"kind": "action", "id": "clear"}]}
        ]
    });
    serde_json::from_value::<ConfigurationContribution>(base.clone())
        .unwrap()
        .validate()
        .unwrap();
    for items in [
        json!([]),
        json!([{"kind": "toggle", "key": "missing"}]),
        json!([{"kind": "toggle", "key": "limit"}]),
        json!([{"kind": "action", "id": "missing"}]),
        json!([{"kind": "toggle", "key": "enabled"}, {"kind": "toggle", "key": "enabled"}])
    ] {
        let mut candidate = base.clone();
        candidate["quickMenu"][0]["items"] = items;
        assert!(
            serde_json::from_value::<ConfigurationContribution>(candidate)
                .unwrap()
                .validate()
                .is_err()
        );
    }
    let mut oversized = base.clone();
    oversized["quickMenu"] = json!(vec![base["quickMenu"][0].clone(); 9]);
    assert!(
        serde_json::from_value::<ConfigurationContribution>(oversized)
            .unwrap()
            .validate()
            .is_err()
    );
    let mut platform = base;
    platform["properties"]["enabled"]["platforms"] = json!(["windows"]);
    let contribution: ConfigurationContribution = serde_json::from_value(platform).unwrap();
    let visible = contribution.for_platform(TargetPlatform::Macos);
    visible.validate().unwrap();
    assert_eq!(visible.quick_menu.len(), 1);
    assert_eq!(visible.quick_menu[0].title, "Danger zone".into());
}

#[test]
fn group_identity_is_explicit_and_conflicting_definitions_are_rejected() {
    let base = json!({"title":"Settings", "properties": {
        "first": {"title":"First", "type":"boolean", "default":true, "persistence":"beforeApply", "group":{"id":"first", "title":"Options"}},
        "second": {"title":"Second", "type":"boolean", "default":false, "persistence":"beforeApply", "group":{"id":"second", "title":"Options"}}
    }, "quickMenu":[{"id":"first", "title":"Options", "items":[{"kind":"toggle", "key":"first"}]}]});
    serde_json::from_value::<ConfigurationContribution>(base.clone())
        .unwrap()
        .validate()
        .unwrap();
    let mut conflict = base.clone();
    conflict["properties"]["second"]["group"] = json!({"id":"first", "title":"Different"});
    assert!(
        serde_json::from_value::<ConfigurationContribution>(conflict)
            .unwrap()
            .validate()
            .is_err()
    );
    let mut conflict = base.clone();
    conflict["quickMenu"][0]["title"] = json!("Different");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(conflict)
            .unwrap()
            .validate()
            .is_err()
    );
    let mut invalid = base.clone();
    invalid["properties"]["first"]["group"]["id"] = json!("$configuration");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(invalid)
            .unwrap()
            .validate()
            .is_err()
    );
    let mut invalid_menu = base.clone();
    invalid_menu["quickMenu"][0]["id"] = json!("$menu");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(invalid_menu)
            .unwrap()
            .validate()
            .is_err()
    );
    let mut legacy = base;
    legacy["properties"]["first"]["group"] = json!("Options");
    assert!(serde_json::from_value::<ConfigurationContribution>(legacy).is_err());
}

#[test]
fn inline_property_actions_validate_target_uniqueness_and_platform_visibility() {
    let valid = json!({
        "title": "Settings",
        "properties": {
            "proxy": {"title": "Proxy", "type": "string", "default": "", "persistence": "afterApply", "platforms": ["macos"]},
            "other": {"title": "Other", "type": "string", "default": "", "persistence": "afterApply"}
        },
        "actions": [{
            "action": {"id": "proxy.test", "title": "Test proxy", "icon": "play", "style": "secondary", "enabled": true, "allow_default_execution": false, "group": null},
            "description": "Test proxy connection.",
            "property": "proxy",
            "successLabel": "Connected"
        }],
        "quickMenu": [{
            "id": "proxy-menu",
            "title": "Proxy",
            "items": [{"kind": "action", "id": "proxy.test"}]
        }]
    });
    let parsed: ConfigurationContribution = serde_json::from_value(valid.clone()).unwrap();
    parsed.validate().unwrap();
    let mac = parsed.for_platform(TargetPlatform::Macos);
    assert_eq!(mac.actions.len(), 1);
    assert_eq!(mac.quick_menu.len(), 1);
    let win = parsed.for_platform(TargetPlatform::Windows);
    assert!(win.actions.is_empty());
    assert!(win.quick_menu.is_empty());

    let mut confirmed = valid.clone();
    confirmed["actions"][0]["action"]["confirmation_title"] = json!("Confirm?");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(confirmed)
            .unwrap()
            .validate()
            .is_err()
    );

    let mut destructive = valid.clone();
    destructive["actions"][0]["action"]["style"] = json!("destructive");
    destructive["actions"][0]["action"]["confirmation_title"] = json!("Confirm?");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(destructive)
            .unwrap()
            .validate()
            .is_err()
    );

    let mut unknown = valid.clone();
    unknown["actions"][0]["property"] = json!("missing");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(unknown)
            .unwrap()
            .validate()
            .is_err()
    );

    let mut non_string = valid.clone();
    non_string["properties"]["count"] = json!({
        "title": "Count",
        "type": "integer",
        "default": 1,
        "minimum": 0,
        "maximum": 10,
        "persistence": "afterApply"
    });
    non_string["actions"][0]["property"] = json!("count");
    assert!(
        serde_json::from_value::<ConfigurationContribution>(non_string)
            .unwrap()
            .validate()
            .is_err()
    );

    let mut duplicate = valid;
    duplicate["actions"].as_array_mut().unwrap().push(json!({
        "action": {"id": "proxy.test2", "title": "Test proxy 2", "style": "secondary", "enabled": true, "allow_default_execution": false, "group": null},
        "description": "Duplicate property action.",
        "property": "proxy"
    }));
    assert!(
        serde_json::from_value::<ConfigurationContribution>(duplicate)
            .unwrap()
            .validate()
            .is_err()
    );
}

#[test]
fn installed_extension_excludes_inline_property_actions_from_search_entries() {
    use nanika_extension_package::{InstalledExtension, parse_extension_manifest};

    let entrypoint = format!("bin/{}/fixture", nanika_platform::target_triple());
    let manifest_json = serde_json::json!({
        "format": "nanika-extension",
        "manifestVersion": 1,
        "id": "com.example.inline",
        "name": "Inline Fixture",
        "icon": "assets/icon.png",
        "version": "0.1.0",
        "hostApi": "^0.1",
        "activation": "onDemand",
        "targets": { nanika_platform::target_triple(): { "entrypoint": entrypoint } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1 },
        "contributes": {
            "configuration": {
                "title": "Settings",
                "properties": {
                    "proxy": {
                        "title": "Proxy",
                        "type": "string",
                        "default": "",
                        "persistence": "afterApply"
                    }
                },
                "actions": [{
                    "action": {
                        "id": "proxy.test",
                        "title": "Test proxy",
                        "icon": "play",
                        "style": "secondary",
                        "enabled": true,
                        "allow_default_execution": false,
                        "group": null
                    },
                    "description": "Test proxy connection.",
                    "property": "proxy"
                }]
            },
            "commands": [{
                "command": "open",
                "title": "Open",
                "description": "Open fixture",
                "action": {
                    "id": "command.execute",
                    "title": "Open",
                    "style": "primary",
                    "enabled": true,
                    "allow_default_execution": true
                }
            }]
        }
    })
    .to_string();
    let parsed = parse_extension_manifest(&manifest_json).unwrap();
    let installed = InstalledExtension::from_manifest(
        parsed,
        std::path::PathBuf::from(entrypoint),
        std::path::PathBuf::from("unused"),
        false
    )
    .unwrap();
    assert!(
        installed
            .configuration_search_values
            .contains_key("field:proxy")
    );
    assert!(
        !installed
            .configuration_search_values
            .contains_key("action:proxy.test")
    );
}
