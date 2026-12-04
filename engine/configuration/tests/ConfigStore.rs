use nanika_config::{ConfigError, ConfigStore};
use uuid::Uuid;

#[test]
fn comments_are_accepted_at_the_typed_boundary() {
    let root = std::env::temp_dir().join(format!("nanika-config-jsonc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let file = store.config_file();
    std::fs::write(
        &file,
        r#"{
          // keep this comment
          "formatVersion": 1,
          "enabled": true
        }"#
    )
    .expect("write JSONC");
    let value: serde_json::Value = store.load(&file).expect("JSONC should parse");
    assert_eq!(value["enabled"], true);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn backups_preserve_relative_config_paths() {
    let root = std::env::temp_dir().join(format!("nanika-config-backups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let value = serde_json::json!({"formatVersion": 1});
    for extension in ["one", "two"] {
        let path = store
            .config_root()
            .join("extensions")
            .join(extension)
            .join("settings.jsonc");
        std::fs::create_dir_all(path.parent().expect("settings parent"))
            .expect("settings parent should exist");
        std::fs::write(&path, "{}\n").expect("initial settings should exist");
        store.save(&path, &value).expect("settings should save");
        assert!(
            root.join("backups/config/extensions")
                .join(extension)
                .join("settings.jsonc")
                .is_file()
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn relative_machine_roots_are_rejected_without_writing() {
    assert!(ConfigStore::open("relative-machine").is_err());
}

#[test]
fn loads_are_confined_to_configuration_paths() {
    let root = std::env::temp_dir().join(format!(
        "nanika-config-load-boundary-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let outside = root.join("outside.jsonc");
    std::fs::write(&outside, "{}\n").expect("outside file should exist");

    let result = store.load::<serde_json::Value>(&outside);

    assert!(matches!(result, Err(ConfigError::Invalid(_))));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn targeted_updates_preserve_comments_and_validate_the_result() {
    let root = std::env::temp_dir().join(format!(
        "nanika-config-targeted-update-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let file = store.config_file();
    std::fs::write(
        &file,
        "{\n  // retained\n  \"formatVersion\": 1,\n  \"hotkey\": \"Ctrl+Space\"\n}\n"
    )
    .expect("config should exist");

    let value: serde_json::Value = store
        .update(
            &file,
            [("hotkey".to_owned(), serde_json::json!("Alt+Space"))],
            |_| Ok(())
        )
        .expect("targeted update should succeed");

    assert_eq!(value["hotkey"], "Alt+Space");
    assert!(
        std::fs::read_to_string(&file)
            .expect("config should be readable")
            .contains("// retained")
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn targeted_updates_create_missing_files() {
    let root = std::env::temp_dir().join(format!(
        "nanika-config-targeted-create-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let file = store.config_root().join("extensions/test/settings.jsonc");

    let value: serde_json::Value = store
        .update(
            &file,
            [("enabled".to_owned(), serde_json::json!(true))],
            |_| Ok(())
        )
        .expect("targeted update should create the file");

    assert_eq!(value["enabled"], true);
    assert!(file.is_file());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rejected_targeted_updates_leave_the_original_untouched() {
    let root = std::env::temp_dir().join(format!(
        "nanika-config-targeted-validation-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(&root).expect("store should open");
    let file = store.config_file();
    let original = "{\n  \"enabled\": false\n}\n";
    std::fs::write(&file, original).expect("config should exist");

    let result = store.update::<serde_json::Value>(
        &file,
        [("enabled".to_owned(), serde_json::json!(true))],
        |_| Err("rejected".to_owned())
    );

    assert!(matches!(result, Err(ConfigError::Invalid(_))));
    assert_eq!(
        std::fs::read_to_string(&file).expect("config should remain readable"),
        original
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn all_managed_writes_reject_unsupported_versions_without_touching_backups() {
    let root = std::env::temp_dir().join(format!("nanika-version-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("machine")).unwrap();
    let path = store.extension_configuration_file("test.extension");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = r#"{"formatVersion":2,"values":{"future":true}}"#;
    std::fs::write(&path, original).unwrap();
    let value = serde_json::json!({"formatVersion":1,"values":{}});
    assert!(store.save(&path, &value).is_err());
    assert!(
        store
            .update::<serde_json::Value>(&path, [("formatVersion".into(), 1.into())], |_| Ok(()))
            .is_err()
    );
    assert!(
        store
            .update_object::<serde_json::Value>(&path, "values", [("future".into(), None)], |_| Ok(
                ()
            ))
            .is_err()
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert!(
        !root
            .join("machine/backups/config/extensions/test.extension/settings.jsonc")
            .exists()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn configuration_is_fixed_under_the_data_root() {
    let root = std::env::temp_dir().join(format!("nanika-fixed-config-{}", Uuid::new_v4()));
    let store = ConfigStore::open(&root).unwrap();
    assert_eq!(store.config_root(), root.join("config"));
    assert!(store.config_root().is_dir());
    let outside = root.join("outside.jsonc");
    assert!(store.save(&outside, &serde_json::json!({})).is_err());
    assert!(!outside.exists());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    std::fs::remove_dir_all(root).unwrap();
}
