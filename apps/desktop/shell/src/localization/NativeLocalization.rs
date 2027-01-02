use std::sync::Mutex;

use nanika_localization::LocalizationSnapshot;
use tauri::Manager;

use super::host_resources;
use super::native_localization_state::NativeLocalizationState;

/// Stable native menu items retain their identity while only their presentation changes.
pub(crate) struct NativeLocalization {
    _open: tauri::menu::MenuItem<tauri::Wry>,
    _quit: tauri::menu::MenuItem<tauri::Wry>,
    _applied: Mutex<NativeLocalizationState>
}

impl NativeLocalization {
    pub(crate) fn new(
        open: tauri::menu::MenuItem<tauri::Wry>,
        quit: tauri::menu::MenuItem<tauri::Wry>
    ) -> Self {
        Self {
            _open: open,
            _quit: quit,
            _applied: Mutex::new(Default::default())
        }
    }

    pub(crate) fn menu_items(
        &self
    ) -> (
        tauri::menu::MenuItem<tauri::Wry>,
        tauri::menu::MenuItem<tauri::Wry>
    ) {
        (self._open.clone(), self._quit.clone())
    }

    #[cfg(feature = "e2e")]
    pub(crate) fn labels(&self) -> tauri::Result<[String; 2]> {
        Ok([self._open.text()?, self._quit.text()?])
    }

    pub(crate) fn apply(
        &self,
        app: &tauri::AppHandle,
        snapshot: LocalizationSnapshot
    ) -> Result<(), String> {
        let mut applied = self
            ._applied
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let settings = app.get_webview_window("settings");
        applied.apply(snapshot, settings.is_some(), || {
            let label = |id| host_resources::format(snapshot.locale, id, 128);
            // Prepare all text before touching native objects; an invalid resource cannot half-apply.
            let open = label("tray-open")?;
            let quit = label("tray-quit")?;
            let title = label("settings-window-title")?;
            self._open
                .set_text(open)
                .map_err(|error| error.to_string())?;
            self._quit
                .set_text(quit)
                .map_err(|error| error.to_string())?;
            if let Some(settings) = settings {
                settings
                    .set_title(&title)
                    .map_err(|error| error.to_string())?;
            }
            Ok(())
        })
    }
}
