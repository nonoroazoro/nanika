use tauri::Manager;

pub(crate) fn hide_window(window: &tauri::Window) -> Result<bool, String> {
    // Hiding an NSOpenPanel sheet's parent also hides the panel, without completing it.
    // Its callback then never settles the command and the parent stays modal/disabled.
    if window.state::<super::FilePicker>().owns(window.label()) {
        return Ok(false);
    }
    let webview = window
        .get_webview_window(window.label())
        .ok_or_else(|| "window webview is unavailable".to_owned())?;
    window.hide().map_err(|error| error.to_string())?;
    // Window visibility alone does not update WebView2 document activity.
    // Wry maps this to WebView2 IsVisible and WKWebView setHidden.
    webview.as_ref().hide().map_err(|error| error.to_string())?;
    Ok(true)
}

pub(crate) fn show_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    window.as_ref().show().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())
}

pub(crate) fn focus_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    window.set_focus().map_err(|error| error.to_string())?;
    if window.state::<super::FilePicker>().owns(window.label()) {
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
