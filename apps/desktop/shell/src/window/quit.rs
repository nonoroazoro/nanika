use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// Called off the event loop while the shell admission barrier is held.
pub(crate) fn confirm(app: &tauri::AppHandle) -> bool {
    match _confirm(app) {
        Ok(approved) => approved,
        Err(error) => {
            tracing::error!(%error, "could not present quit confirmation; accepted work continues");
            false
        }
    }
}

fn _confirm(app: &tauri::AppHandle) -> Result<bool, String> {
    let locale = app
        .state::<crate::settings::HostSettings>()
        .snapshot()
        .localization
        .locale;
    let text = |id| crate::localization::host_resources::format(locale, id, 1024);
    Ok(app
        .dialog()
        .message(text("quit-work-description")?)
        .title(text("quit-work-title")?)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            text("quit-work-stop")?,
            text("quit-work-keep")?
        ))
        .blocking_show())
}
