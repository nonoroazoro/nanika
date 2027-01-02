use nanika_config::{ConfigStore, LauncherPreferences, ThemePreference};

fn store(name: &str) -> (std::path::PathBuf, ConfigStore) {
    let root = std::env::temp_dir().join(format!(
        "nanika-host-preferences-{name}-{}",
        uuid::Uuid::new_v4()
    ));
    let store = ConfigStore::open(root.join("config"), root.join("backups")).unwrap();
    (root, store)
}

#[test]
fn host_preferences_work_without_any_extension_and_survive_reopen() {
    let (root, store) = store("zero-extensions");
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    assert_eq!(
        preferences.launcher_shortcut,
        nanika_config::LauncherShortcut::Unconfigured
    );
    assert_eq!(preferences.theme, ThemePreference::System);
    assert_eq!(
        preferences.language,
        nanika_localization::LanguagePreference::System
    );
    assert!(preferences.hide_on_blur);
    preferences.launcher_shortcut =
        nanika_config::LauncherShortcut::Bound("Ctrl+Alt+KeyK".to_owned());
    preferences.theme = ThemePreference::Dark;
    preferences.language = nanika_localization::LanguagePreference::SimplifiedChinese;
    preferences.hide_on_blur = false;
    preferences.save(&store).unwrap();
    let loaded = LauncherPreferences::load(&store).unwrap();
    assert_eq!(loaded.launcher_shortcut, preferences.launcher_shortcut);
    assert_eq!(loaded.theme, ThemePreference::Dark);
    assert_eq!(
        loaded.language,
        nanika_localization::LanguagePreference::SimplifiedChinese
    );
    assert!(!loaded.hide_on_blur);
    assert!(!store.extensions_file().exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn host_saves_preserve_comments_and_do_not_touch_extension_configuration() {
    let (root, store) = store("isolation");
    let extension = store
        .extension_configuration_file("test.extension")
        .unwrap();
    store
        .save(
            &extension,
            &serde_json::json!({"formatVersion": 1, "values": {"enabled": true}})
        )
        .unwrap();
    let original_extension = std::fs::read(&extension).unwrap();
    std::fs::write(store.config_file(), "{\n// User theme preference\n\"formatVersion\":1,\"launcherShortcut\":\"Alt+Space\",\"theme\":\"system\",\"hideOnBlur\":true\n}\n").unwrap();
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    preferences.theme = ThemePreference::Light;
    preferences.language = nanika_localization::LanguagePreference::English;
    preferences.save(&store).unwrap();
    assert!(
        std::fs::read_to_string(store.config_file())
            .unwrap()
            .contains("// User theme preference")
    );
    assert_eq!(std::fs::read(extension).unwrap(), original_extension);
    let saved = store
        .load::<LauncherPreferences>(store.config_file())
        .unwrap();
    assert_eq!(
        saved.language,
        nanika_localization::LanguagePreference::English
    );
    assert_eq!(saved.theme, ThemePreference::Light);
    assert_eq!(saved.launcher_shortcut.binding(), Some("Alt+Space"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_preferences_cannot_replace_a_saved_file() {
    let (root, store) = store("invalid");
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    preferences.save(&store).unwrap();
    let before = std::fs::read(store.config_file()).unwrap();
    preferences.launcher_shortcut = nanika_config::LauncherShortcut::Bound("\n".to_owned());
    assert!(preferences.save(&store).is_err());
    assert_eq!(std::fs::read(store.config_file()).unwrap(), before);
    preferences.launcher_shortcut = nanika_config::LauncherShortcut::Bound("Alt+Space".to_owned());
    preferences.format_version = 2;
    assert!(preferences.save(&store).is_err());
    assert_eq!(std::fs::read(store.config_file()).unwrap(), before);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_options_use_defaults_while_syntax_errors_block_overwrite() {
    let (root, store) = store("defaults");
    let invalid_values = r#"{"formatVersion":1,"launcherShortcut":"\n","theme":"dark","hideOnBlur":"wrong","language":"es"}"#;
    std::fs::create_dir_all(store.config_root()).unwrap();
    std::fs::write(store.config_file(), invalid_values).unwrap();
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    assert_eq!(
        preferences.launcher_shortcut,
        nanika_config::LauncherShortcut::Disabled
    );
    assert!(preferences.hide_on_blur);
    assert_eq!(
        preferences.language,
        nanika_localization::LanguagePreference::System
    );
    assert_eq!(preferences.theme, ThemePreference::Dark);
    assert_eq!(
        std::fs::read_to_string(store.config_file()).unwrap(),
        invalid_values
    );
    preferences.hide_on_blur = false;
    preferences.save(&store).unwrap();
    let saved = store
        .load::<LauncherPreferences>(store.config_file())
        .unwrap();
    assert!(!saved.hide_on_blur);
    assert_eq!(
        saved.launcher_shortcut,
        nanika_config::LauncherShortcut::Disabled
    );

    let malformed = "{ malformed";
    std::fs::write(store.config_file(), malformed).unwrap();
    let preferences = LauncherPreferences::load(&store).unwrap();
    assert_eq!(preferences.theme, ThemePreference::System);
    assert!(preferences.save(&store).is_err());
    assert_eq!(
        std::fs::read_to_string(store.config_file()).unwrap(),
        malformed
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_save_cleans_unknown_v1_options_but_preserves_future_files() {
    let (root, store) = store("version-admission");
    let original = include_str!("fixtures/launcher-v1.jsonc");
    std::fs::create_dir_all(store.config_root()).unwrap();
    std::fs::write(store.config_file(), original).unwrap();
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    assert_eq!(preferences.theme, ThemePreference::Dark);
    preferences.hide_on_blur = false;
    preferences.save(&store).unwrap();
    assert!(
        !std::fs::read_to_string(store.config_file())
            .unwrap()
            .contains("unsupportedOption")
    );
    let future = original.replace("\"formatVersion\": 1", "\"formatVersion\": 2");
    std::fs::write(store.config_file(), &future).unwrap();
    let preferences = LauncherPreferences::load(&store).unwrap();
    assert!(
        preferences
            .save(&store)
            .unwrap_err()
            .contains("unsupported configuration format 2")
    );
    assert_eq!(
        std::fs::read_to_string(store.config_file()).unwrap(),
        future
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn only_an_explicit_choice_confirms_the_suggested_shortcut() {
    let (root, store) = store("shortcut-choice");
    let mut preferences = LauncherPreferences::load(&store).unwrap();
    preferences.theme = ThemePreference::Dark;
    preferences.save(&store).unwrap();
    let mut reopened = LauncherPreferences::load(&store).unwrap();
    assert_eq!(
        reopened.launcher_shortcut,
        nanika_config::LauncherShortcut::Unconfigured
    );
    assert_eq!(reopened.launcher_shortcut.binding(), None);
    reopened.launcher_shortcut =
        nanika_config::LauncherShortcut::Bound(LauncherPreferences::DEFAULT_SHORTCUT.to_owned());
    reopened.save(&store).unwrap();
    let confirmed = LauncherPreferences::load(&store).unwrap();
    assert_eq!(confirmed.launcher_shortcut.binding(), Some("Alt+Space"));
    std::fs::remove_dir_all(root).unwrap();
}
