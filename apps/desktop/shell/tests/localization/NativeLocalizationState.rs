use super::NativeLocalizationState;
use nanika_localization::{LanguagePreference, LocalizationSnapshot};

#[test]
fn partial_updates_retry_and_cannot_be_overwritten_by_an_older_request() {
    let english = LocalizationSnapshot::new(LanguagePreference::English, None);
    let chinese = english
        .updated(LanguagePreference::SimplifiedChinese, None)
        .unwrap();
    let restored = chinese.updated(LanguagePreference::English, None).unwrap();
    let mut state = NativeLocalizationState::default();
    let mut labels = ["English", "English"];
    state.apply(english, true, || Ok(())).unwrap();
    assert!(
        state
            .apply(chinese, true, || {
                labels[0] = "Chinese";
                Err("Native item unavailable".into())
            })
            .is_err()
    );
    state
        .apply(english, true, || {
            panic!("an old request cannot overwrite a newer partial update")
        })
        .unwrap();
    state
        .apply(restored, true, || {
            labels = ["English", "English"];
            Ok(())
        })
        .unwrap();
    assert_eq!(labels, ["English", "English"]);
    state
        .apply(restored, true, || {
            panic!("a completed update does not repaint")
        })
        .unwrap();
}

#[test]
fn retrying_the_failed_revision_reapplies_all_native_text() {
    let snapshot = LocalizationSnapshot::default();
    let mut state = NativeLocalizationState::default();
    assert!(
        state
            .apply(snapshot, true, || Err("Native update failed".into()))
            .is_err()
    );
    let mut applied = false;
    state
        .apply(snapshot, true, || {
            applied = true;
            Ok(())
        })
        .unwrap();
    assert!(applied);
    let explicit = snapshot.updated(LanguagePreference::English, None).unwrap();
    state
        .apply(explicit, true, || {
            panic!("a preference-only change does not repaint native UI")
        })
        .unwrap();
}

#[test]
fn lazily_created_settings_window_applies_existing_locale_on_creation() {
    let chinese = LocalizationSnapshot::new(LanguagePreference::SimplifiedChinese, None);
    let mut state = NativeLocalizationState::default();
    let mut calls = 0;
    state
        .apply(chinese, false, || {
            calls += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(calls, 1);
    state
        .apply(chinese, true, || {
            calls += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(calls, 2);
    state
        .apply(chinese, true, || {
            panic!("already applied settings title does not repaint")
        })
        .unwrap();
}
