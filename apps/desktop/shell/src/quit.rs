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
        .state::<crate::host_settings::HostSettings>()
        .snapshot()
        .localization
        .locale;
    let resources = crate::host_resources::resources()?;
    let text = |id| {
        resources.format(
            locale,
            &nanika_protocol::message(id, []),
            nanika_platform::target_platform().as_str(),
            1024,
            false
        )
    };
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
