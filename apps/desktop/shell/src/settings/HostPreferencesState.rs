/// The saved preferences and effective presentation state share one transaction lock.
#[derive(Clone)]
pub(crate) struct HostPreferencesState {
    pub(crate) shortcut_error: Option<nanika_host::OperationError>,
    pub(crate) preferences: nanika_config::LauncherPreferences,
    pub(crate) localization: nanika_localization::LocalizationSnapshot
}

impl HostPreferencesState {
    pub(crate) fn needs_shortcut_setup(&self) -> bool {
        self.preferences.launcher_shortcut.is_unconfigured()
    }
}
