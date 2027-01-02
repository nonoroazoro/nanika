use nanika_config::{ConfigError, ConfigStore};
use uuid::Uuid;

#[test]
fn comments_are_accepted_at_the_typed_boundary() {
    let root = std::env::temp_dir().join(format!("nanika-config-jsonc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let file = store.config_file();
    std::fs::create_dir_all(store.config_root()).expect("create config root");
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
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let value = serde_json::json!({"formatVersion": 1});
    for extension in ["com.example.one", "com.example.two"] {
        let path = store.extension_configuration_file(extension).unwrap();
        std::fs::create_dir_all(path.parent().expect("settings parent"))
            .expect("settings parent should exist");
        std::fs::write(&path, "{}\n").expect("initial settings should exist");
        store.save(&path, &value).expect("settings should save");
        assert!(
            root.join("backups/extensions")
                .join(format!("{extension}.jsonc"))
                .is_file()
        );
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn relative_machine_roots_are_rejected_without_writing() {
    assert!(ConfigStore::open("relative-machine", root_abs()).is_err());
    assert!(ConfigStore::open(root_abs(), "relative-backups").is_err());
}

fn root_abs() -> std::path::PathBuf {
    std::env::temp_dir()
}

#[test]
fn loads_are_confined_to_configuration_paths() {
    let root = std::env::temp_dir().join(format!(
        "nanika-config-load-boundary-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let outside = root.join("outside.jsonc");
    std::fs::create_dir_all(&root).expect("create test root");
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
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let file = store.config_file();
    std::fs::create_dir_all(store.config_root()).expect("create config root");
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
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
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
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let file = store.config_file();
    let original = "{\n  \"enabled\": false\n}\n";
    std::fs::create_dir_all(store.config_root()).expect("create config root");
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
            .join("backups/extensions/test.extension.jsonc")
            .exists()
    );
}

#[test]
fn all_managed_writes_reject_unsupported_versions_without_touching_backups() {
    let root = std::env::temp_dir().join(format!("nanika-version-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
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
fn open_leaves_missing_roots_untouched_until_first_write() {
    use nanika_config::{ConfigStatus, LauncherPreferences, LauncherShortcut};

    let root = std::env::temp_dir().join(format!("nanika-lazy-config-{}", Uuid::new_v4()));
    let _ = std::fs::remove_dir_all(&root);
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
    assert!(!root.exists());
    assert_eq!(
        store.inspect(store.config_file()).unwrap(),
        ConfigStatus::Absent
    );
    let defaults = LauncherPreferences::load(&store).unwrap();
    assert_eq!(defaults.launcher_shortcut, LauncherShortcut::Unconfigured);
    assert!(!root.exists());

    let mut configured = defaults;
    configured.launcher_shortcut = LauncherShortcut::Disabled;
    configured.save(&store).unwrap();
    assert!(store.config_file().is_file());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn configuration_is_confined_to_config_root() {
    let root = std::env::temp_dir().join(format!("nanika-fixed-config-{}", Uuid::new_v4()));
    let config_root = root.join("config");
    let store = ConfigStore::open(&config_root, root.join("backups")).unwrap();
    assert_eq!(store.config_root(), config_root);
    assert!(!store.config_root().exists());
    let outside = root.join("outside.jsonc");
    assert!(store.save(&outside, &serde_json::json!({})).is_err());
    assert!(!outside.exists());
    assert!(!root.exists());
}

#[test]
fn extension_configuration_file_rejects_invalid_extension_ids() {
    let root = std::env::temp_dir().join(format!("nanika-invalid-ext-id-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
    for bad_id in ["foo/bar", "../escape", "CON", ""] {
        assert!(matches!(
            store.extension_configuration_file(bad_id),
            Err(ConfigError::Invalid(_))
        ));
    }
    assert!(store.extension_configuration_file("nanika.chat").is_ok());
    assert!(!root.exists());
}

#[test]
fn syntax_broken_non_object_and_non_integer_version_files_are_rejected_without_overwrite() {
    let root = std::env::temp_dir().join(format!("nanika-syntax-guard-{}", Uuid::new_v4()));
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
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
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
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

#[test]
fn open_rejects_filesystem_roots_and_overlapping_backup_dirs() {
    let root = std::env::temp_dir().join(format!("nanika-open-guards-{}", Uuid::new_v4()));
    let fs_root = if cfg!(windows) {
        std::path::Path::new(r"C:\")
    } else {
        std::path::Path::new("/")
    };
    assert!(matches!(
        ConfigStore::open(fs_root, root.join("backups")),
        Err(ConfigError::Invalid(_))
    ));
    assert!(matches!(
        ConfigStore::open(root.join("config"), fs_root),
        Err(ConfigError::Invalid(_))
    ));
    assert!(matches!(
        ConfigStore::open(root.join("config"), root.join("config")),
        Err(ConfigError::Invalid(_))
    ));
    assert!(matches!(
        ConfigStore::open(root.join("config"), root.join("config/backups")),
        Err(ConfigError::Invalid(_))
    ));
    assert!(matches!(
        ConfigStore::open(root.join("config/nested"), root.join("config")),
        Err(ConfigError::Invalid(_))
    ));

    let dot_segment = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\Users\alice\.\nanika")
    } else {
        std::path::PathBuf::from("/Users/alice/./nanika")
    };
    let parent_segment = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\tmp\..\escaped")
    } else {
        std::path::PathBuf::from("/tmp/../escaped")
    };
    let trailing_dot = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\tmp\nanika\.")
    } else {
        std::path::PathBuf::from("/tmp/nanika/.")
    };
    for invalid in [dot_segment, parent_segment, trailing_dot] {
        assert!(matches!(
            ConfigStore::open(&invalid, root.join("backups")),
            Err(ConfigError::Invalid(_))
        ));
        assert!(matches!(
            ConfigStore::open(root.join("config"), &invalid),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let non_utf8_dot = std::path::Path::new(OsStr::from_bytes(b"/tmp/\xff/./nanika"));
        assert!(matches!(
            ConfigStore::open(non_utf8_dot, root.join("backups")),
            Err(ConfigError::Invalid(_))
        ));
        let non_utf8_valid = root.join(OsStr::from_bytes(b"non-utf8-\xff-nanika"));
        let non_utf8_backups = root.join(OsStr::from_bytes(b"non-utf8-\xff-backups"));
        let result = ConfigStore::open(&non_utf8_valid, &non_utf8_backups);
        assert!(!matches!(result, Err(ConfigError::Invalid(_))));
        drop(result);
    }
}

#[cfg(unix)]
#[test]
fn unix_config_directories_and_files_use_private_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let root = std::env::temp_dir().join(format!("nanika-config-perms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let config_root = root.join("config");
    let backup_root = root.join("backups");
    let store = ConfigStore::open(&config_root, &backup_root).expect("store should open");
    assert!(!config_root.exists());

    let ext_file = store
        .extension_configuration_file("com.example.perms")
        .expect("extension config path");
    store
        .save(
            &ext_file,
            &serde_json::json!({ "formatVersion": 1, "values": {} })
        )
        .expect("initial save");
    store
        .save(
            &ext_file,
            &serde_json::json!({ "formatVersion": 1, "values": { "k": 1 } })
        )
        .expect("overwrite save creates backup");

    let dir_mode = std::fs::metadata(&config_root)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);

    let ext_dir_mode = std::fs::metadata(ext_file.parent().unwrap())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let file_mode = std::fs::metadata(&ext_file).unwrap().permissions().mode() & 0o777;
    let backup_file = backup_root.join("extensions/com.example.perms.jsonc");
    let backup_mode = std::fs::metadata(&backup_file)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;

    assert_eq!(ext_dir_mode, 0o700);
    assert_eq!(file_mode, 0o600);
    assert_eq!(backup_mode, 0o600);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn inspect_reports_config_states_without_creating_files_and_enforces_root() {
    use nanika_config::ConfigStatus;

    let root = std::env::temp_dir().join(format!("nanika-config-inspect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let config_root = root.join("config");
    let backup_root = root.join("backups");
    let store = ConfigStore::open(&config_root, &backup_root).expect("store should open");

    let missing = store.config_file();
    assert_eq!(store.inspect(&missing).unwrap(), ConfigStatus::Absent);
    assert!(!root.exists());

    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::write(
        &missing,
        "// comment\n{\"formatVersion\": 1, \"theme\": \"dark\"}\n"
    )
    .unwrap();
    assert_eq!(
        store.inspect(&missing).unwrap(),
        ConfigStatus::Current { version: 1 }
    );

    std::fs::write(&missing, "{\"formatVersion\": 2}\n").unwrap();
    assert_eq!(
        store.inspect(&missing).unwrap(),
        ConfigStatus::UnsupportedNewer {
            current_version: 2,
            target_version: 1
        }
    );

    for invalid in [
        "{ malformed",
        "[]",
        "{}",
        "{\"formatVersion\": 0}",
        "{\"formatVersion\": \"1\"}"
    ] {
        std::fs::write(&missing, invalid).unwrap();
        assert_eq!(store.inspect(&missing).unwrap(), ConfigStatus::Invalid);
    }

    assert!(matches!(
        store.inspect(root.join("outside.jsonc")),
        Err(ConfigError::Invalid(_))
    ));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn extension_configuration_commands_round_trip_and_preserve_comments_and_values() {
    use nanika_config::{CommandPreference, ExtensionConfigurationFile};

    let root = std::env::temp_dir().join(format!("nanika-config-commands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store =
        ConfigStore::open(root.join("config"), root.join("backups")).expect("store should open");
    let file = store
        .extension_configuration_file("com.example.commands")
        .expect("extension config path");
    std::fs::create_dir_all(file.parent().expect("parent")).expect("create parent");
    std::fs::write(
        &file,
        "{\n  // keep comment\n  \"formatVersion\": 1,\n  \"values\": { \"enabled\": true }\n}\n"
    )
    .expect("seed jsonc");

    let updated: ExtensionConfigurationFile = store
        .update_object(
            &file,
            "commands",
            [
                (
                    "trash.empty".to_owned(),
                    Some(
                        serde_json::to_value(CommandPreference {
                            enabled: true,
                            require_confirmation: Some(false)
                        })
                        .expect("serialize preference")
                    )
                ),
                (
                    "shutdown".to_owned(),
                    Some(
                        serde_json::to_value(CommandPreference {
                            enabled: false,
                            require_confirmation: None
                        })
                        .expect("serialize preference")
                    )
                )
            ],
            ExtensionConfigurationFile::validate_format
        )
        .expect("update commands");

    assert_eq!(updated.values["enabled"], true);
    assert_eq!(
        updated.commands["trash.empty"],
        CommandPreference {
            enabled: true,
            require_confirmation: Some(false)
        }
    );
    assert_eq!(
        updated.commands["shutdown"],
        CommandPreference {
            enabled: false,
            require_confirmation: None
        }
    );
    let raw = std::fs::read_to_string(&file).expect("read jsonc");
    assert!(raw.contains("// keep comment"));

    let reloaded: ExtensionConfigurationFile = store.load(&file).expect("reload config");
    assert_eq!(reloaded, updated);

    let cleared: ExtensionConfigurationFile = store
        .update_object(
            &file,
            "commands",
            [("trash.empty".to_owned(), None)],
            ExtensionConfigurationFile::validate_format
        )
        .expect("remove command override");
    assert!(!cleared.commands.contains_key("trash.empty"));
    assert!(!cleared.commands["shutdown"].enabled);
    assert_eq!(cleared.values["enabled"], true);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn open_rejects_existing_regular_file_at_root_or_ancestor_without_mutating_it() {
    let root = std::env::temp_dir().join(format!("nanika-config-non-dir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    let blocker = root.join("blocker");
    std::fs::write(&blocker, b"user-file").expect("write regular file");

    assert!(matches!(
        ConfigStore::open(&blocker, root.join("backups")),
        Err(ConfigError::Io(_))
    ));
    assert!(matches!(
        ConfigStore::open(blocker.join("config"), root.join("backups")),
        Err(ConfigError::Io(_))
    ));
    assert_eq!(std::fs::read(&blocker).expect("read blocker"), b"user-file");
    assert!(!root.join("backups").exists());

    let _ = std::fs::remove_dir_all(root);
}
