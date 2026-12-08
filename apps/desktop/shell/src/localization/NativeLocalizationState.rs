use nanika_localization::{LocalizationSnapshot, SupportedLocale};

/// Native APIs can fail after a partial update. The latest requested revision and
/// fully applied locale are separate facts; the caller serializes native mutations.
#[derive(Default)]
pub(crate) struct NativeLocalizationState {
    _revision: u64,
    _locale: Option<SupportedLocale>,
    _settings_locale: Option<SupportedLocale>
}

impl NativeLocalizationState {
    pub(crate) fn apply(
        &mut self,
        snapshot: LocalizationSnapshot,
        has_settings_window: bool,
        update: impl FnOnce() -> Result<(), String>
    ) -> Result<(), String> {
        if snapshot.revision < self._revision {
            return Ok(());
        }
        self._revision = snapshot.revision;
        let menu_matches = self._locale == Some(snapshot.locale);
        let settings_matches =
            !has_settings_window || self._settings_locale == Some(snapshot.locale);
        if menu_matches && settings_matches {
            return Ok(());
        }
        if !menu_matches {
            self._locale = None;
        }
        if !settings_matches {
            self._settings_locale = None;
        }
        update()?;
        self._locale = Some(snapshot.locale);
        if has_settings_window {
            self._settings_locale = Some(snapshot.locale);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/localization/NativeLocalizationState.rs"]
mod tests;
