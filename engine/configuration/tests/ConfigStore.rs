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

fn _assert_rejected_without_overwrite(
    root: &std::path::Path,
    store: &ConfigStore,
    path: &std::path::Path,
    original: &str,
    expect_parse_error: bool
) {
    std::fs::write(path, original).unwrap();
    let save_err = store
        .save(path, &serde_json::json!({"formatVersion": 1, "values": {}}))
        .unwrap_err();
    let update_err = store
        .update::<serde_json::Value>(path, [("formatVersion".into(), 1.into())], |_| Ok(()))
        .unwrap_err();
    let update_object_err = store
        .update_object::<serde_json::Value>(path, "values", [("key".into(), None)], |_| Ok(()))
        .unwrap_err();
    for error in [save_err, update_err, update_object_err] {
        if expect_parse_error {
            assert!(matches!(error, ConfigError::Parse(_)), "got {error:?}");
        } else {
            assert!(matches!(error, ConfigError::Invalid(_)), "got {error:?}");
        }
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), original);
    assert!(
        !root
            .join("machine/backups/config/extensions/test.extension/settings.jsonc")
            .exists()
    );
}

#[test]
fn all_managed_writes_reject_unsupported_versions_without_touching_backups() {
    let root = std::env::temp_dir().join(format!("nanika-version-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("machine")).unwrap();
    let path = store
        .extension_configuration_file("test.extension")
        .unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    _assert_rejected_without_overwrite(
        &root,
        &store,
        &path,
        r#"{"formatVersion":2,"values":{"future":true}}"#,
        false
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

#[test]
fn extension_configuration_file_rejects_invalid_extension_ids() {
    let root = std::env::temp_dir().join(format!("nanika-invalid-ext-id-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("machine")).unwrap();
    for bad_id in ["foo/bar", "../escape", "CON", ""] {
        assert!(matches!(
            store.extension_configuration_file(bad_id),
            Err(ConfigError::Invalid(_))
        ));
    }
    assert!(
        store
            .extension_configuration_file("com.nanika.chat")
            .is_ok()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn syntax_broken_non_object_and_non_integer_version_files_are_rejected_without_overwrite() {
    let root = std::env::temp_dir().join(format!("nanika-syntax-guard-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("machine")).unwrap();
    let path = store
        .extension_configuration_file("test.extension")
        .unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for (original, expect_parse_error) in [
        ("{ malformed", true),
        ("", false),
        ("// comment only\n", false),
        ("[]", false),
        ("null", false),
        ("\"text\"", false),
        (r#"{"formatVersion":"2","values":{}}"#, false),
        (r#"{"formatVersion":1.5,"values":{}}"#, false)
    ] {
        _assert_rejected_without_overwrite(&root, &store, &path, original, expect_parse_error);
    }

    let non_object_member = r#"{"formatVersion":1,"values":[]}"#;
    std::fs::write(&path, non_object_member).unwrap();
    let err = store
        .update_object::<serde_json::Value>(
            &path,
            "values",
            [("key".into(), Some(serde_json::json!(true)))],
            |_| Ok(())
        )
        .unwrap_err();
    assert!(matches!(err, ConfigError::Invalid(_)));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), non_object_member);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn concurrent_atomic_saves_do_not_collide_on_temp_names() {
    let root = std::env::temp_dir().join(format!("nanika-concurrent-save-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("machine")).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let workers = (0..4)
        .map(|index| {
            let store = store.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let path = store
                    .extension_configuration_file(&format!("com.example.ext{index}"))
                    .unwrap();
                barrier.wait();
                for round in 0..10 {
                    store
                        .save(
                            &path,
                            &serde_json::json!({"formatVersion": 1, "values": {"round": round}})
                        )
                        .unwrap();
                }
            })
        })
        .collect::<Vec<_>>();
    for worker in workers {
        worker.join().unwrap();
    }
    std::fs::remove_dir_all(root).unwrap();
}
