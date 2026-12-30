use std::sync::atomic::Ordering;

use tauri::Manager;

use super::window_visibility::{focus_window, hide_window, show_window};
use super::{SettingsWindow, SettingsWindowAction};
use crate::settings::SettingsEvent;

// WebView construction stays on blocking workers; presentation stays on the shell thread.
pub(crate) fn show_settings(
    app: &tauri::AppHandle,
    extension_id: Option<String>
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("onboarding") {
        return super::onboarding::present(&window);
    }
    prepare_settings(app)?;
    let owner = app.clone();
    app.run_on_main_thread(move || {
        let state = owner.state::<SettingsWindow>();
        let navigation = {
            let mut current = state
                .navigation
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            current.revision += 1;
            current.extension_id = extension_id;
            current.clone()
        };
        // A cold WebView receives the retained destination in read_settings instead.
        if state.ready.load(Ordering::Acquire)
            && let Err(error) = owner
                .state::<crate::DesktopState>()
                .settings()
                .send_event(SettingsEvent::Navigation { navigation })
        {
            tracing::error!(%error, "settings destination could not be delivered");
        }
        owner
            .state::<SettingsWindow>()
            .requested
            .store(true, Ordering::Release);
        if let Some(window) = owner.get_webview_window("settings")
            && let Err(error) = _present(&window)
        {
            tracing::error!(%error, "settings could not open");
        }
    })
    .map_err(|error| error.to_string())
}

pub(crate) fn prepare_settings(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<SettingsWindow>();
    let _creation = state
        .creation
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if app.get_webview_window("settings").is_none() {
        let config = app
            .config()
            .app
            .windows
            .iter()
            .find(|config| config.label == "settings")
            .ok_or("Settings window configuration is missing.")?;
        let locale = app
            .state::<crate::settings::HostSettings>()
            .snapshot()
            .localization
            .locale;
        let title =
            crate::localization::host_resources::format(locale, "settings-window-title", 128)?;
        tauri::WebviewWindowBuilder::from_config(app, config)
            .map_err(|error| error.to_string())?
            .title(title)
            .build()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn ready(window: &tauri::WebviewWindow) -> Result<(), String> {
    window
        .state::<SettingsWindow>()
        .ready
        .store(true, Ordering::Release);
    // Re-send the retained destination after subscription to close the race
    // between read_settings and a concurrent open_settings request.
    let navigation = window
        .state::<SettingsWindow>()
        .navigation
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    window
        .state::<crate::DesktopState>()
        .settings()
        .send_event(SettingsEvent::Navigation { navigation })?;
    _present(window)
}

pub(crate) fn request_close(window: &tauri::Window) -> Result<(), String> {
    window
        .state::<crate::settings::HostSettings>()
        .recording
        .store(false, Ordering::Release);
    if !hide_window(window)? {
        return Ok(());
    }
    let state = window.state::<SettingsWindow>();
    state.ready.store(false, Ordering::Release);
    state.requested.store(false, Ordering::Release);
    window
        .state::<crate::DesktopState>()
        .settings()
        .settings_closed();
    Ok(())
}

pub(crate) fn action(
    window: &tauri::WebviewWindow,
    action: SettingsWindowAction
) -> Result<(), String> {
    match action {
        SettingsWindowAction::Drag => window.start_dragging().map_err(|error| error.to_string()),
        SettingsWindowAction::Minimize => window.minimize().map_err(|error| error.to_string()),
        SettingsWindowAction::ToggleMaximize => {
            if window.is_maximized().map_err(|error| error.to_string())? {
                window.unmaximize().map_err(|error| error.to_string())
            } else {
                window.maximize().map_err(|error| error.to_string())
            }
        }
        SettingsWindowAction::Close => request_close(&window.as_ref().window())
    }
}

pub(crate) fn resized(window: &tauri::Window) -> Result<(), String> {
    let maximized = window.is_maximized().map_err(|error| error.to_string())?;
    if window
        .state::<SettingsWindow>()
        .maximized
        .swap(maximized, Ordering::AcqRel)
        != maximized
    {
        window
            .state::<crate::DesktopState>()
            .settings()
            .send_event(SettingsEvent::WindowState { maximized })?;
    }
    Ok(())
}

fn _present(window: &tauri::WebviewWindow) -> Result<(), String> {
    let state = window.state::<SettingsWindow>();
    if !state.ready.load(Ordering::Acquire) {
        return Ok(());
    }
    if !state.requested.load(Ordering::Acquire) {
        return hide_window(&window.as_ref().window()).map(|_| ());
    }
    window.unminimize().map_err(|error| error.to_string())?;
    window
        .state::<crate::settings::HostSettings>()
        .wake_language_refresh();
    show_window(window)?;
    focus_window(window)
}
