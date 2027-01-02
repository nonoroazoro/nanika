pub(crate) const CUSTOM_SETTINGS_CONTROLS: bool = true;

pub(crate) fn lost_window_focus(window: &tauri::Window) -> Result<bool, String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?.0;
    // WebView2 can transfer keyboard focus within the foreground window while
    // restoring its controller. Only leaving the native window dismisses it.
    #[allow(unsafe_code)]
    Ok(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } != hwnd)
}

pub(crate) fn configure_windows(
    config: &mut tauri::utils::config::Config,
    cache_root: &std::path::Path,
    runtime_root: &std::path::Path
) {
    let webview_dir = cache_root.join("webview");
    let onboarding_dir = runtime_root.join("onboarding-webview");
    for window in &mut config.app.windows {
        if window.label == "onboarding" {
            window.incognito = true;
            window
                .data_directory
                .get_or_insert_with(|| onboarding_dir.clone());
        } else {
            window
                .data_directory
                .get_or_insert_with(|| webview_dir.clone());
        }
        // All WebViews sharing a data directory must use identical scrollbar options.
        window.scroll_bar_style = tauri::utils::config::ScrollBarStyle::FluentOverlay;
        // Native shadows add a frame behind the CSS-rounded transparent surfaces.
        window.shadow = false;
        if window.label == "settings" {
            window.decorations = false;
            window.transparent = true;
        }
    }
}

pub(crate) fn cleanup_onboarding_webview(runtime_root: &std::path::Path) {
    let dir = runtime_root.join("onboarding-webview");
    // WebView2 helper processes release file handles asynchronously right after window teardown.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let _ = std::fs::remove_dir(runtime_root);
}

pub(crate) fn system_tray_icon_size() -> u32 {
    use windows_sys::Win32::UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::{FindWindowW, GetSystemMetrics, SM_CXSMICON}
    };

    #[allow(unsafe_code)]
    let raw = unsafe {
        let tray_hwnd = FindWindowW(windows_sys::w!("Shell_TrayWnd"), std::ptr::null());
        let dpi = if tray_hwnd.is_null() {
            0
        } else {
            GetDpiForWindow(tray_hwnd)
        };
        if dpi > 0 {
            GetSystemMetricsForDpi(SM_CXSMICON, dpi)
        } else {
            GetSystemMetrics(SM_CXSMICON)
        }
    };
    u32::try_from(raw).ok().filter(|&px| px >= 16).unwrap_or(32)
}
