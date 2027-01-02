use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering}
};

use nanika_config::{ConfigStore, LauncherPreferences, LauncherShortcut};
use nanika_host::{OperationError, OperationErrorCode as Code};
use nanika_localization::LocalizationSnapshot;
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use super::{HostPreferencesState, HostSettingsChange, HostSettingsFailure, SettingsWriteResult};
use crate::worker::{CoalescedMode, CoalescedWorker};

type ShortcutCallback = Arc<dyn Fn(&tauri::AppHandle, bool) + Send + Sync>;

pub(crate) struct HostSettings {
    store: ConfigStore,
    _save_lock: Mutex<()>,
    preferences: Mutex<HostPreferencesState>,
    _on_shortcut: ShortcutCallback,
    pub(crate) recording: AtomicBool,
    pub(crate) hide_on_blur: AtomicBool,
    _locale_observer: Mutex<Option<nanika_platform::LanguageChangeObserver>>,
    _language_refresh: Mutex<Option<CoalescedWorker>>,
    startup: Mutex<Option<nanika_platform::StartupService>>
}

impl HostSettings {
    pub(crate) fn open(
        paths: &nanika_storage::NanikaPaths,
        on_shortcut: ShortcutCallback
    ) -> Result<Self, String> {
        let store = ConfigStore::open(paths.config_root(), paths.config_backups_dir())
            .map_err(|error| error.to_string())?;
        let mut preferences = LauncherPreferences::load(&store)?;
        if let Some(value) = preferences.launcher_shortcut.binding()
            && let Err(error) = parse(value)
        {
            tracing::warn!(%error, "invalid launcher shortcut; leaving unbound");
            preferences.launcher_shortcut = LauncherShortcut::Disabled;
        }
        let hide_on_blur = AtomicBool::new(preferences.hide_on_blur);
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let startup = nanika_platform::StartupService::spawn(executable)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            _save_lock: Mutex::new(()),
            preferences: Mutex::new(HostPreferencesState {
                shortcut_error: None,
                localization: LocalizationSnapshot::new(
                    preferences.language,
                    nanika_platform::preferred_ui_languages().as_deref()
                ),
                preferences
            }),
            _on_shortcut: on_shortcut,
            recording: AtomicBool::new(false),
            hide_on_blur,
            _locale_observer: Mutex::new(None),
            _language_refresh: Mutex::new(None),
            startup: Mutex::new(Some(startup))
        })
    }

    pub(crate) fn current(&self) -> LauncherPreferences {
        self.snapshot().preferences
    }

    pub(crate) fn snapshot(&self) -> HostPreferencesState {
        self.preferences
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub(crate) fn install_language_refresh(
        &self,
        app: tauri::AppHandle,
        on_localization: Arc<dyn Fn(LocalizationSnapshot) + Send + Sync>
    ) -> Result<(), String> {
        let refresh_app = app;
        let worker = CoalescedWorker::spawn(
            "nanika-language-refresh",
            CoalescedMode::FollowUp,
            move || {
                if let Err(error) = refresh_app
                    .state::<HostSettings>()
                    .refresh_language(&refresh_app, &*on_localization)
                {
                    tracing::error!(%error, "system language refresh failed");
                }
            }
        )
        .map_err(|error| error.to_string())?;
        let sender = worker
            .wake_sender()
            .ok_or_else(|| "Language refresh worker must support follow-up wakes.".to_owned())?;
        let observer = nanika_platform::LanguageChangeObserver::install(sender)?;
        *self
            ._locale_observer
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(observer);
        *self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(worker);
        Ok(())
    }

    pub(crate) fn wake_language_refresh(&self) {
        if let Some(worker) = self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            worker.wake();
        }
    }

    /// Record the initial result before the settings WebView reads its first snapshot.
    pub(crate) fn initialize_shortcut(
        &self,
        register: impl FnOnce(&str) -> Result<(), OperationError>
    ) {
        if let Some(value) = self.current().launcher_shortcut.binding()
            && let Err(error) = register(value)
        {
            tracing::warn!(%error, "launcher shortcut unavailable");
            self.preferences
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .shortcut_error = Some(error);
        }
    }

    pub(crate) fn register_shortcut(
        app: &tauri::AppHandle,
        value: &str
    ) -> Result<(), OperationError> {
        app.global_shortcut()
            .on_shortcut(parse(value)?, |app, shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    let settings = app.state::<HostSettings>();
                    let recording = settings.recording.load(Ordering::Acquire);
                    if !recording
                        && let Some(delay) =
                            nanika_platform::current_hotkey_delivery_delay(shortcut.id())
                    {
                        tracing::debug!(delay_ms = delay.as_millis(), "global shortcut delivered");
                    }
                    (settings._on_shortcut)(app, recording);
                }
            })
            .map_err(|error| {
                tracing::warn!(%error, shortcut = value, "global shortcut registration failed");
                OperationError::new(Code::ShortcutRegistrationFailed)
            })
    }

    pub(crate) fn save(
        &self,
        app: &tauri::AppHandle,
        request: HostSettingsChange,
        on_localization: impl FnOnce(LocalizationSnapshot)
    ) -> Result<SettingsWriteResult<LauncherPreferences>, HostSettingsFailure> {
        let _save = self
            ._save_lock
            .try_lock()
            .map_err(|_| OperationError::new(Code::OperationPending))?;
        let current = self.snapshot();
        let mut updated = current.preferences.clone();
        let shortcut_edit = matches!(request, HostSettingsChange::LauncherShortcut(_));
        match request {
            HostSettingsChange::LauncherShortcut(value) => {
                updated.launcher_shortcut =
                    value.map_or(LauncherShortcut::Disabled, LauncherShortcut::Bound)
            }
            HostSettingsChange::Theme(value) => updated.theme = value,
            HostSettingsChange::Language(value) => updated.language = value,
            HostSettingsChange::HideOnBlur(value) => updated.hide_on_blur = value
        }
        let language_changed = updated.language != current.preferences.language;
        let languages = (language_changed
            && updated.language == nanika_localization::LanguagePreference::System)
            .then(nanika_platform::preferred_ui_languages)
            .flatten();
        if language_changed {
            current
                .localization
                .updated(updated.language, languages.as_deref())
                .map_err(|error| {
                    tracing::warn!(%error, "language update failed");
                    OperationError::new(Code::LanguageUpdateFailed)
                })?;
        }
        let result = self._save(app, updated, &current, shortcut_edit);
        let outcome = self._commit_and_confirm(
            shortcut_edit,
            language_changed,
            languages.as_deref(),
            result,
            on_localization,
            LauncherPreferences::load
        );
        drop(_save);
        let (mut outcome, applied_localization) = outcome?;
        // Native menu calls may wait for the event loop. Never hold preferences or save locks here.
        if language_changed
            && outcome.error.is_none()
            && let Some(native) = app.try_state::<crate::localization::NativeLocalization>()
            && let Err(error) = native.apply(app, applied_localization)
        {
            tracing::warn!(%error, "native menu localization update failed");
            outcome.error = Some(OperationError::new(Code::NativeLanguageUpdateFailed).into());
        }
        if outcome.error.is_none()
            && language_changed
            && outcome.values.language == nanika_localization::LanguagePreference::System
        {
            self.wake_language_refresh();
        }
        Ok(outcome)
    }

    pub(crate) fn refresh_language(
        &self,
        app: &tauri::AppHandle,
        on_localization: &(impl Fn(LocalizationSnapshot) + ?Sized)
    ) -> Result<(), String> {
        let needs_system = {
            let prefs = self
                .preferences
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            prefs.preferences.language == nanika_localization::LanguagePreference::System
        };
        let languages = if needs_system {
            let languages = nanika_platform::preferred_ui_languages();
            if languages.is_none() {
                tracing::warn!("preferred UI languages unavailable; retaining current locale");
            }
            languages
        } else {
            None
        };
        let (applied, changed) = {
            let mut current = self
                .preferences
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if current.preferences.language == nanika_localization::LanguagePreference::System {
                let updated = current
                    .localization
                    .updated(current.preferences.language, languages.as_deref())?;
                if updated != current.localization {
                    current.localization = updated;
                    (updated, true)
                } else {
                    (current.localization, false)
                }
            } else {
                (current.localization, false)
            }
        };
        if changed {
            on_localization(applied);
        }
        if let Some(native) = app.try_state::<crate::localization::NativeLocalization>() {
            native.apply(app, applied)?;
        }
        Ok(())
    }

    pub(crate) fn startup(
        &self,
        enabled: Option<bool>
    ) -> Result<nanika_platform::StartupStatus, OperationError> {
        let startup = self
            .startup
            .try_lock()
            .map_err(|_| OperationError::new(Code::OperationPending))?;
        let startup = startup
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::ApplicationShuttingDown))?;
        let code = if enabled.is_some() {
            Code::StartupWriteUnconfirmed
        } else {
            Code::StartupReadFailed
        };
        let reply = match enabled {
            Some(enabled) => startup.set_enabled(enabled),
            None => startup.query()
        }
        .map_err(|error| OperationError::with_detail(code, error.to_string()))?;
        let status = reply
            .recv()
            .map_err(|error| OperationError::with_detail(code, error.to_string()))?
            .map_err(|error| OperationError::with_detail(code, error.to_string()))?;
        Ok(status)
    }

    pub(crate) fn shutdown(&self) {
        // Drop system observer before shutting down its worker thread.
        let observer = self
            ._locale_observer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        drop(observer);
        let worker = self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(worker) = worker {
            worker.shutdown();
        }
        let startup = self
            .startup
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(startup) = startup {
            startup.shutdown();
        }
    }

    fn _commit_and_confirm(
        &self,
        shortcut_edit: bool,
        language_changed: bool,
        languages: Option<&[String]>,
        result: Result<LauncherPreferences, HostSettingsFailure>,
        on_localization: impl FnOnce(LocalizationSnapshot),
        confirm: impl FnOnce(&ConfigStore) -> Result<LauncherPreferences, String>
    ) -> Result<
        (
            SettingsWriteResult<LauncherPreferences>,
            LocalizationSnapshot
        ),
        HostSettingsFailure
    > {
        let commit = self._commit_save(
            result.as_ref().ok(),
            language_changed,
            languages,
            shortcut_edit
        );
        let (state, localization_to_publish, commit_error) = match commit {
            Ok((state, published)) => (state, published, None),
            Err(error) => (self.snapshot(), None, Some(error))
        };
        if let Some(published) = localization_to_publish {
            on_localization(published);
        }
        let saved = confirm(&self.store).map_err(|error| {
            HostSettingsFailure::confirmation_failed(result.as_ref().err(), error)
        })?;
        let effective = match (&result, &commit_error) {
            (Ok(saved_prefs), None) if state.shortcut_error.is_none() => Some(saved_prefs.clone()),
            _ => None
        };
        let error = match (result.err(), commit_error) {
            (Some(err), _) => Some(err),
            (None, Some(err)) => Some(err.into()),
            (None, None) => None
        };
        Ok((
            SettingsWriteResult {
                values: state.preferences,
                saved,
                effective,
                error
            },
            state.localization
        ))
    }

    fn _commit_save(
        &self,
        updated: Option<&LauncherPreferences>,
        language_changed: bool,
        languages: Option<&[String]>,
        shortcut_edit: bool
    ) -> Result<(HostPreferencesState, Option<LocalizationSnapshot>), OperationError> {
        let mut prefs = self
            .preferences
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut published = None;
        if let Some(updated) = updated {
            if language_changed {
                let next = prefs
                    .localization
                    .updated(updated.language, languages)
                    .map_err(|error| {
                        tracing::warn!(%error, "commit language update failed");
                        OperationError::new(Code::LanguageUpdateFailed)
                    })?;
                if next != prefs.localization {
                    prefs.localization = next;
                    published = Some(next);
                }
            }
            if shortcut_edit {
                prefs.shortcut_error = None;
            }
            prefs.preferences = updated.clone();
        }
        Ok((prefs.clone(), published))
    }

    fn _save(
        &self,
        app: &tauri::AppHandle,
        updated: LauncherPreferences,
        current: &HostPreferencesState,
        shortcut_edit: bool
    ) -> Result<LauncherPreferences, HostSettingsFailure> {
        _persist_preferences(
            &updated,
            &current.preferences,
            shortcut_edit && current.shortcut_error.is_some(),
            |preferences| preferences.save(&self.store),
            |shortcut| Self::register_shortcut(app, shortcut),
            |shortcut| {
                app.global_shortcut().unregister(shortcut).map_err(|error| {
                    tracing::warn!(%error, ?shortcut, "global shortcut release failed");
                    None
                })
            }
        )?;
        // Unrelated preference writes must not repaint every native window.
        if updated.theme != current.preferences.theme {
            app.set_theme(native_theme(updated.theme));
        }
        self.hide_on_blur
            .store(updated.hide_on_blur, Ordering::Release);
        Ok(updated)
    }
}

pub(crate) fn native_theme(theme: nanika_config::ThemePreference) -> Option<tauri::Theme> {
    match theme {
        nanika_config::ThemePreference::System => None,
        nanika_config::ThemePreference::Light => Some(tauri::Theme::Light),
        nanika_config::ThemePreference::Dark => Some(tauri::Theme::Dark)
    }
}

fn parse(value: &str) -> Result<Shortcut, OperationError> {
    if value.len() > 128 {
        return Err(OperationError::new(Code::InvalidShortcut));
    }
    let shortcut: Shortcut = value.parse().map_err(|error| {
        tracing::warn!(%error, shortcut = value, "invalid launcher shortcut");
        OperationError::new(Code::InvalidShortcut)
    })?;
    use tauri_plugin_global_shortcut::Modifiers;
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err(OperationError::new(Code::ShortcutModifiersRequired));
    }
    Ok(shortcut)
}

// Registration and persistence remain ordered here; callers own locks and publication.
fn _persist_preferences(
    updated: &LauncherPreferences,
    current: &LauncherPreferences,
    recovering_shortcut: bool,
    mut persist: impl FnMut(&LauncherPreferences) -> Result<(), String>,
    register: impl FnOnce(&str) -> Result<(), OperationError>,
    mut unregister: impl FnMut(Shortcut) -> Result<(), Option<String>>
) -> Result<(), HostSettingsFailure> {
    updated.validate().map_err(|error| {
        tracing::warn!(%error, "invalid host preferences");
        OperationError::new(Code::InvalidHostPreferences)
    })?;
    let next = updated.launcher_shortcut.binding().map(parse).transpose()?;
    // A failed startup registration owns no chord, even on a same-key retry.
    let previous = if recovering_shortcut {
        None
    } else {
        current.launcher_shortcut.binding().map(parse).transpose()?
    };
    let changed = next != previous;
    if changed && let Some(value) = updated.launcher_shortcut.binding() {
        register(value)?;
    }
    if let Err(detail) = persist(updated) {
        let mut failure = HostSettingsFailure::from(OperationError::with_detail(
            Code::PreferencesSaveFailed,
            detail
        ));
        if changed && let Some(next) = next {
            failure.cleanup = unregister(next)
                .err()
                .map(|detail| Box::new(_operation_error(Code::ShortcutCleanupFailed, detail)));
        }
        return Err(failure);
    }
    if changed
        && let Some(previous) = previous
        && let Err(detail) = unregister(previous)
    {
        let mut failure =
            HostSettingsFailure::from(_operation_error(Code::ShortcutReleaseFailed, detail));
        failure.rollback = persist(current).err().map(|detail| {
            Box::new(OperationError::with_detail(
                Code::PreferencesRollbackFailed,
                detail
            ))
        });
        failure.cleanup = next
            .and_then(|key| unregister(key).err())
            .map(|detail| Box::new(_operation_error(Code::ShortcutCleanupFailed, detail)));
        return Err(failure);
    }
    Ok(())
}

fn _operation_error(code: Code, detail: Option<String>) -> OperationError {
    match detail {
        Some(detail) => OperationError::with_detail(code, detail),
        None => OperationError::new(code)
    }
}

#[cfg(test)]
#[path = "../../tests/settings/HostSettings.rs"]
mod tests;
