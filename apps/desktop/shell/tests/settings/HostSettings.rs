use super::{_persist_preferences, parse};
use nanika_config::{LauncherPreferences, ThemePreference};
use nanika_host::{OperationError, OperationErrorCode as Code};
use std::cell::RefCell;

#[test]
fn explicit_tray_only_choice_survives_restart_without_registering_or_reopening_setup() {
    let dir = std::env::temp_dir().join(format!("nanika-tray-only-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = nanika_storage::NanikaPaths::from_home(&dir);
    let settings = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert!(
        !dir.exists(),
        "opening unconfigured settings before onboarding saves must not create .nanika"
    );
    let current = settings.current();
    assert!(settings.snapshot().needs_shortcut_setup());
    settings.initialize_shortcut(|_| panic!("No shortcut before Get started"));
    let mut cleared = current.clone();
    cleared.launcher_shortcut = nanika_config::LauncherShortcut::Disabled;
    _persist_preferences(
        &cleared,
        &current,
        false,
        |value| value.save(&settings.store),
        |_| panic!("Clearing must not register the suggestion"),
        |_| panic!("There was no previous binding")
    )
    .unwrap();
    assert!(dir.exists());
    settings.shutdown();
    let reopened = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert!(!reopened.snapshot().needs_shortcut_setup());
    assert_eq!(
        reopened.current().launcher_shortcut,
        nanika_config::LauncherShortcut::Disabled
    );
    reopened.initialize_shortcut(|_| panic!("Tray-only mode must remain unbound"));
    reopened.shutdown();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn accepting_the_suggestion_registers_it_once_and_clearing_releases_it() {
    let chosen = _preferences("Alt+Space");
    let mut pending = chosen.clone();
    pending.launcher_shortcut = nanika_config::LauncherShortcut::Unconfigured;
    let mut registered = false;
    _persist_preferences(
        &chosen,
        &pending,
        false,
        |_| Ok(()),
        |key| {
            assert_eq!(key, "Alt+Space");
            registered = true;
            Ok(())
        },
        |_| panic!("The suggestion was never active")
    )
    .unwrap();
    assert!(registered);
    let mut cleared = chosen.clone();
    cleared.launcher_shortcut = nanika_config::LauncherShortcut::Disabled;
    let mut released = Vec::new();
    _persist_preferences(
        &cleared,
        &chosen,
        false,
        |_| Ok(()),
        |_| panic!("No replacement"),
        |key| {
            released.push(key);
            Ok(())
        }
    )
    .unwrap();
    assert_eq!(released, [parse("Alt+Space").unwrap()]);
}

#[test]
fn unavailable_startup_shortcut_can_be_retried_or_replaced_without_releasing_it() {
    let dir = std::env::temp_dir().join(format!(
        "nanika-shortcut-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let paths = nanika_storage::NanikaPaths::from_home(&dir);
    let settings = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert!(settings.snapshot().needs_shortcut_setup());
    settings.initialize_shortcut(|_| panic!("No shortcut before onboarding"));
    settings.preferences.lock().unwrap().preferences = _preferences("Alt+Space");
    for shortcut in ["Alt+Space", "Ctrl+KeyK"] {
        let conflict = OperationError::new(Code::ShortcutRegistrationFailed);
        settings.initialize_shortcut(|_| Err(conflict.clone()));
        assert_eq!(settings.snapshot().shortcut_error, Some(conflict));
        assert!(!settings.snapshot().needs_shortcut_setup());

        let mut current = settings.current();
        current.theme = ThemePreference::Dark;
        let (outcome, _) = settings
            ._commit_and_confirm(
                false,
                false,
                None,
                Ok(current.clone()),
                |_| {},
                |_| Ok(current.clone())
            )
            .unwrap();
        assert!(outcome.effective.is_none());
        assert!(settings.snapshot().shortcut_error.is_some());

        let mut updated = current.clone();
        updated.launcher_shortcut = nanika_config::LauncherShortcut::Bound(shortcut.into());
        let mut registered = false;
        _persist_preferences(
            &updated,
            &current,
            true,
            |preferences| preferences.save(&settings.store),
            |value| {
                assert_eq!(value, shortcut);
                registered = true;
                Ok(())
            },
            |_| panic!("No previous shortcut was registered")
        )
        .unwrap();
        assert!(registered);

        let (outcome, _) = settings
            ._commit_and_confirm(
                true,
                false,
                None,
                Ok(updated),
                |_| {},
                LauncherPreferences::load
            )
            .unwrap();
        assert_eq!(outcome.saved.launcher_shortcut.binding(), Some(shortcut));
        assert_eq!(
            outcome.effective.unwrap().launcher_shortcut.binding(),
            Some(shortcut)
        );
        assert!(!settings.snapshot().needs_shortcut_setup());
    }
    settings.shutdown();
    let reopened = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert!(!reopened.snapshot().needs_shortcut_setup());
    reopened.shutdown();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_or_conflicting_shortcuts_do_not_persist_or_release_the_current_shortcut() {
    let current = _preferences("Alt+Space");
    for shortcut in ["KeyA", "invalid shortcut", "Ctrl+KeyK"] {
        let updated = _preferences(shortcut);
        let failure = _persist_preferences(
            &updated,
            &current,
            false,
            |_| panic!("Rejected shortcuts cannot write preferences"),
            |_| Err(OperationError::new(Code::ShortcutRegistrationFailed)),
            |_| panic!("Rejected shortcuts cannot release existing registration")
        )
        .unwrap_err();
        assert!(failure.rollback.is_none());
        assert!(failure.cleanup.is_none());
        if shortcut == "invalid shortcut" {
            assert_eq!(failure.primary, OperationError::new(Code::InvalidShortcut));
        }
        if shortcut == "Ctrl+KeyK" {
            assert_eq!(
                failure.primary,
                OperationError::new(Code::ShortcutRegistrationFailed)
            );
        }
    }
}

#[test]
fn failed_save_releases_only_the_new_shortcut_and_retains_cleanup_failure() {
    let current = _preferences("Alt+Space");
    let updated = _preferences("Ctrl+KeyK");
    let calls = RefCell::new(Vec::new());
    let failure = _persist_preferences(
        &updated,
        &current,
        false,
        |_| {
            calls.borrow_mut().push("save");
            Err("disk full".into())
        },
        |_| {
            calls.borrow_mut().push("register");
            Ok(())
        },
        |shortcut| {
            assert_eq!(
                shortcut,
                parse(updated.launcher_shortcut.binding().unwrap()).unwrap()
            );
            calls.borrow_mut().push("cleanup");
            Err(Some("release denied".into()))
        }
    )
    .unwrap_err();
    assert_eq!(*calls.borrow(), ["register", "save", "cleanup"]);
    assert_eq!(
        failure.primary,
        OperationError::with_detail(Code::PreferencesSaveFailed, "disk full")
    );
    assert_eq!(
        failure.cleanup.as_deref(),
        Some(&OperationError::with_detail(
            Code::ShortcutCleanupFailed,
            "release denied"
        ))
    );
    assert!(failure.rollback.is_none());
}

#[test]
fn release_failure_keeps_all_recovery_causes_and_runs_both_recovery_steps() {
    let current = _preferences("Alt+Space");
    let updated = _preferences("Ctrl+KeyK");
    for rollback_fails in [false, true] {
        for cleanup_fails in [false, true] {
            let calls = RefCell::new(Vec::new());
            let failure = _persist_preferences(
                &updated,
                &current,
                false,
                |value| {
                    if value.launcher_shortcut == updated.launcher_shortcut {
                        calls.borrow_mut().push("save");
                        Ok(())
                    } else {
                        calls.borrow_mut().push("rollback");
                        if rollback_fails {
                            Err("restore denied".into())
                        } else {
                            Ok(())
                        }
                    }
                },
                |_| {
                    calls.borrow_mut().push("register");
                    Ok(())
                },
                |shortcut| {
                    if shortcut == parse(current.launcher_shortcut.binding().unwrap()).unwrap() {
                        calls.borrow_mut().push("release old");
                        Err(Some("old shortcut remains active".into()))
                    } else {
                        calls.borrow_mut().push("cleanup");
                        if cleanup_fails {
                            Err(Some("new shortcut remains active".into()))
                        } else {
                            Ok(())
                        }
                    }
                }
            )
            .unwrap_err();
            assert_eq!(
                *calls.borrow(),
                ["register", "save", "release old", "rollback", "cleanup"]
            );
            assert_eq!(
                failure.primary,
                OperationError::with_detail(
                    Code::ShortcutReleaseFailed,
                    "old shortcut remains active"
                )
            );
            assert_eq!(failure.rollback.is_some(), rollback_fails);
            assert_eq!(failure.cleanup.is_some(), cleanup_fails);
            assert!(failure.confirmation.is_none());
            let wire = serde_json::to_value(&failure).unwrap();
            assert_eq!(wire["kind"], "HostSettingsFailure");
            assert_eq!(wire["primary"]["code"], "shortcutReleaseFailed");
            assert!(!format!("{failure:?}").contains("remains active"));
            let unconfirmed = super::HostSettingsFailure::confirmation_failed(
                Some(&failure),
                "read denied".into()
            );
            assert_eq!(unconfirmed.primary, failure.primary);
            assert_eq!(unconfirmed.rollback, failure.rollback);
            assert_eq!(unconfirmed.cleanup, failure.cleanup);
            assert_eq!(
                unconfirmed.confirmation.as_deref(),
                Some(&OperationError::with_detail(
                    Code::PreferencesConfirmationFailed,
                    "read denied"
                ))
            );
            assert!(failure.confirmation.is_none());
        }
    }
}

#[test]
fn preference_only_changes_do_not_touch_shortcut_registration() {
    let current = _preferences("Alt+Space");
    let mut updated = current.clone();
    updated.language = nanika_localization::LanguagePreference::SimplifiedChinese;
    let mut saved = false;
    _persist_preferences(
        &updated,
        &current,
        false,
        |value| {
            assert_eq!(value.language, updated.language);
            saved = true;
            Ok(())
        },
        |_| panic!("Language changes do not register shortcuts"),
        |_| panic!("Language changes do not release shortcuts")
    )
    .unwrap();
    assert!(saved);
}

#[test]
fn commit_save_preserves_concurrent_language_refresh_and_keeps_revisions_monotonic() {
    let dir = std::env::temp_dir().join(format!(
        "nanika-host-settings-race-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = nanika_storage::NanikaPaths::from_home(&dir);
    let settings = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert_eq!(
        settings.current().launcher_shortcut,
        nanika_config::LauncherShortcut::Unconfigured
    );

    // Simulate System -> SimplifiedChinese pushed by background refresh_language.
    let refreshed = {
        let mut state = settings.preferences.lock().unwrap();
        let next = state
            .localization
            .updated(
                nanika_localization::LanguagePreference::System,
                Some(&["zh-Hans".to_owned()])
            )
            .unwrap();
        state.localization = next;
        next
    };

    // Saving an unrelated host setting (Theme) while System stays active must not regress revision or locale.
    let mut theme_only = settings.current();
    theme_only.theme = nanika_config::ThemePreference::Dark;
    let (applied, published) = settings
        ._commit_save(Some(&theme_only), false, None, false)
        .unwrap();
    assert!(published.is_none());
    assert_eq!(applied.localization, refreshed);
    assert_eq!(settings.snapshot().localization, refreshed);

    // Explicitly switching language after concurrent refresh_language must advance revision strictly.
    let mut explicit_en = settings.current();
    explicit_en.language = nanika_localization::LanguagePreference::English;
    let (applied, published) = settings
        ._commit_save(Some(&explicit_en), true, None, false)
        .unwrap();
    assert_eq!(
        applied.localization.locale,
        nanika_localization::SupportedLocale::English
    );
    assert!(applied.localization.revision > refreshed.revision);
    assert_eq!(published, Some(applied.localization));

    settings.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn confirmation_read_failure_preserves_committed_preferences_and_localization() {
    let dir = std::env::temp_dir().join(format!(
        "nanika-host-settings-confirm-fail-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = nanika_storage::NanikaPaths::from_home(&dir);
    let store =
        nanika_config::ConfigStore::open(paths.config_root(), paths.config_backups_dir()).unwrap();
    std::fs::create_dir_all(store.config_root()).unwrap();
    std::fs::write(
        store.config_file(),
        r#"{"formatVersion":1,"launcherShortcut":"KeyA","theme":"system","hideOnBlur":true}"#
    )
    .unwrap();
    let settings = super::HostSettings::open(&paths, std::sync::Arc::new(|_, _| {})).unwrap();
    assert_eq!(
        settings.current().launcher_shortcut,
        nanika_config::LauncherShortcut::Disabled
    );

    assert!(!settings.snapshot().needs_shortcut_setup());
    let mut updated = settings.current();
    updated.language = nanika_localization::LanguagePreference::SimplifiedChinese;
    let mut published = Vec::new();
    let Err(err) = settings._commit_and_confirm(
        false,
        true,
        None,
        Ok(updated.clone()),
        |snapshot| published.push(snapshot),
        |_| Err("read denied".into())
    ) else {
        panic!("expected confirmation read failure");
    };

    assert_eq!(
        err.primary,
        OperationError::with_detail(
            nanika_host::OperationErrorCode::PreferencesConfirmationFailed,
            "read denied"
        )
    );
    assert_eq!(settings.current().language, updated.language);
    assert_eq!(
        settings.snapshot().localization.locale,
        nanika_localization::SupportedLocale::SimplifiedChinese
    );
    assert_eq!(published, vec![settings.snapshot().localization]);

    settings.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

fn _preferences(shortcut: &str) -> LauncherPreferences {
    LauncherPreferences {
        format_version: 1,
        launcher_shortcut: nanika_config::LauncherShortcut::Bound(shortcut.into()),
        theme: ThemePreference::System,
        language: nanika_localization::LanguagePreference::English,
        hide_on_blur: true
    }
}
