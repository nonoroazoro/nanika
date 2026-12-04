use tauri::{Manager, WindowEvent};

use crate::LauncherVisibilityAction;

/// Acknowledged navigation owns layout. Streaming updates with the same preset do no native work.
pub(crate) async fn sync_launcher_layout(window: &tauri::WebviewWindow) -> Result<(), String> {
    let preferred = window
        .state::<crate::DesktopState>()
        .preferred_window_size();
    if !window
        .state::<crate::LauncherLayout>()
        .needs_update(preferred)
    {
        return Ok(());
    }
    let target = window.clone();
    let (send, receive) = async_channel::bounded(1);
    window
        .app_handle()
        .run_on_main_thread(move || {
            let result = (|| {
                if !target.is_visible().map_err(|error| error.to_string())?
                    || target.state::<crate::FilePicker>().owns("launcher")
                {
                    return Ok(None);
                }
                // Read the latest route after dispatch; an older acknowledgement cannot resize a newer view.
                let preferred = target
                    .state::<crate::DesktopState>()
                    .preferred_window_size();
                target
                    .state::<crate::LauncherLayout>()
                    .apply(&target, preferred, false)
            })();
            let _ = send.try_send(result);
        })
        .map_err(|error| error.to_string())?;
    let result = async {
        if let Some(completion) = receive.recv().await.map_err(|error| error.to_string())?? {
            completion
                .recv()
                .await
                .map_err(|error| error.to_string())??;
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        window.state::<crate::LauncherLayout>().retry_failed();
    }
    result
}

/// All launcher sources converge here; no WebView acknowledgement controls visibility.
pub(crate) fn request_launcher_visibility(
    app: &tauri::AppHandle,
    action: LauncherVisibilityAction
) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(error) = _update_visibility(&handle, action) {
            tracing::error!(%error, "launcher visibility operation failed");
        }
    })
    .map_err(|error| error.to_string())
}

pub(crate) fn hide_window(window: &tauri::Window) -> Result<(), String> {
    // Hiding an NSOpenPanel sheet's parent also hides the panel, without completing it.
    // Its callback then never settles the command and the parent stays modal/disabled.
    if window.state::<crate::FilePicker>().owns(window.label()) {
        return Ok(());
    }
    let webview = window
        .get_webview_window(window.label())
        .ok_or_else(|| "window webview is unavailable".to_owned())?;
    window.hide().map_err(|error| error.to_string())?;
    // Window visibility alone does not update WebView2 document activity.
    // Wry maps this to WebView2 IsVisible and WKWebView setHidden.
    webview.as_ref().hide().map_err(|error| error.to_string())
}

pub(crate) fn show_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    window.as_ref().show().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())
}

pub(crate) fn focus_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(|error| error.to_string())?;
    if window.state::<crate::FilePicker>().owns(window.label()) {
        // The native modal owns keyboard input until it completes.
        return Ok(());
    }
    // Focusing the native top-level window does not guarantee keyboard focus
    // inside a restored WebView2 controller.
    window
        .as_ref()
        .set_focus()
        .map_err(|error| error.to_string())
}

fn _update_visibility(
    app: &tauri::AppHandle,
    action: LauncherVisibilityAction
) -> Result<(), String> {
    let window = app
        .get_webview_window("launcher")
        .ok_or_else(|| "launcher window is unavailable".to_owned())?;
    let dismiss = match action {
        LauncherVisibilityAction::Show => false,
        LauncherVisibilityAction::Toggle => {
            window.is_visible().map_err(|error| error.to_string())?
        }
        LauncherVisibilityAction::Dismiss => true,
        LauncherVisibilityAction::Blur => {
            // An old focus event must not dismiss a newly focused window.
            if !window
                .state::<crate::host_settings::HostSettings>()
                .hide_on_blur
                .load(std::sync::atomic::Ordering::Acquire)
                || !crate::adapters::lost_window_focus(&window.as_ref().window())?
            {
                return Ok(());
            }
            true
        }
    };
    if dismiss {
        return hide_window(&window.as_ref().window());
    }
    if !window.state::<crate::FilePicker>().owns("launcher") {
        let preferred = app.state::<crate::DesktopState>().preferred_window_size();
        app.state::<crate::LauncherLayout>()
            .apply(&window, preferred, true)?;
    }
    show_window(&window)?;
    focus_window(&window)?;
    app.state::<crate::DesktopState>().refresh_language();
    app.state::<crate::DesktopState>().launcher_opened();
    Ok(())
}

pub(crate) fn handle_window_event(window: &tauri::Window, event: &WindowEvent) {
    if matches!(event, WindowEvent::Focused(true)) {
        window.state::<crate::DesktopState>().refresh_language();
    }
    if window.label() == "settings" && matches!(event, WindowEvent::Focused(false)) {
        window
            .state::<crate::host_settings::HostSettings>()
            .recording
            .store(false, std::sync::atomic::Ordering::Release);
    }
    if window.label() == "settings"
        && let WindowEvent::CloseRequested { api, .. } = event
    {
        api.prevent_close();
        if let Err(error) = crate::settings::request_close(window) {
            tracing::error!(%error, "settings could not close");
        }
    }
    if window.label() == "settings"
        && matches!(event, WindowEvent::Resized(_))
        && let Err(error) = crate::settings::resized(window)
    {
        tracing::error!(%error, "settings window state could not update");
    }

    if window.label() == "launcher"
        && let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, position }) = event
        && !paths.is_empty()
        && window.is_visible().unwrap_or(false)
        && !window.state::<crate::FilePicker>().owns("launcher")
    {
        #[cfg(target_os = "macos")]
        let (x, y) = (position.x, position.y);
        #[cfg(not(target_os = "macos"))]
        let (x, y) = {
            let scale = window
                .scale_factor()
                .ok()
                .filter(|factor| factor.is_finite() && *factor > 0.0)
                .unwrap_or(1.0);
            (position.x / scale, position.y / scale)
        };
        let dropped = paths.clone();
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.state::<crate::DesktopState>()
                .handle_composer_drop(dropped, x, y);
        });
    }

    if window.label() == "launcher"
        && matches!(event, WindowEvent::Focused(false))
        && let Err(error) =
            request_launcher_visibility(window.app_handle(), LauncherVisibilityAction::Blur)
    {
        tracing::error!(%error, "launcher could not hide after losing focus");
    }
}
