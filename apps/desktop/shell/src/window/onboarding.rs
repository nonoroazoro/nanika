use super::window_visibility::{focus_window, show_window};
#[cfg(target_os = "macos")]
use tauri::Manager;

pub(crate) fn prepare(app: &tauri::AppHandle) -> Result<(), String> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == "onboarding")
        .ok_or("Onboarding window configuration is missing.")?;
    tauri::WebviewWindowBuilder::from_config(app, config)
        .map_err(|error| error.to_string())?
        .build()
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn present(window: &tauri::WebviewWindow) -> Result<(), String> {
    show_window(window)?;
    #[cfg(target_os = "macos")]
    if let Err(error) = window
        .app_handle()
        .set_activation_policy(tauri::ActivationPolicy::Regular)
    {
        tracing::warn!(%error, "could not show Nanika in the Dock during onboarding");
    }
    focus_window(window)
}
