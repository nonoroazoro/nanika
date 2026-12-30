use std::io::Cursor;

use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[cfg(target_os = "macos")]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../icons/tray-template.png");
#[cfg(not(target_os = "macos"))]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../icons/32x32.png");

pub(crate) fn install(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let localization = app
        .state::<crate::settings::HostSettings>()
        .snapshot()
        .localization;
    let label = |id| crate::localization::host_resources::format(localization.locale, id, 128);
    let open = MenuItem::with_id(app, "open", label("tray-open")?, true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", label("tray-quit")?, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;

    let builder = TrayIconBuilder::with_id("nanika")
        .tooltip("Nanika")
        .icon_templated(tray_icon()?)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Err(error) = super::window_control::request_launcher_visibility(
                    app,
                    super::LauncherVisibilityAction::Show
                ) {
                    tracing::error!(%error, "tray command could not show launcher");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && let Err(error) = super::window_control::request_launcher_visibility(
                    tray.app_handle(),
                    super::LauncherVisibilityAction::Toggle
                )
            {
                tracing::error!(%error, "tray click could not toggle launcher");
            }
        });
    builder.build(app)?;
    #[cfg(target_os = "macos")]
    super::application_menu::install(app, &quit)?;
    app.manage(crate::localization::NativeLocalization::new(open, quit));
    Ok(())
}

fn tray_icon() -> Result<tauri::image::Image<'static>, String> {
    let mut decoder = png::Decoder::new(Cursor::new(TRAY_ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("tray icon header failed: {error}"))?;
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| "tray icon exceeds addressable buffer size".to_owned())?;
    let mut buffer = vec![0_u8; buffer_size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("tray icon decode failed: {error}"))?;
    let frame = &buffer[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => frame.to_vec(),
        png::ColorType::Rgb => frame
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => frame
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|ga| [ga[0], ga[0], ga[0], ga[1]])
            .collect(),
        png::ColorType::Grayscale => frame.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => {
            return Err("tray icon must expand indexed colors to RGBA".to_owned());
        }
    };
    Ok(tauri::image::Image::new_owned(
        rgba,
        info.width,
        info.height
    ))
}

#[cfg(test)]
mod tests {
    use super::tray_icon;

    #[test]
    fn tray_icon_decodes_cleanly_and_satisfies_template_contract() {
        let icon = tray_icon().expect("bundled tray icon must decode");
        let rgba = icon.rgba();
        assert_eq!(rgba.len(), (icon.width() * icon.height() * 4) as usize);
        let visible_pixels: Vec<_> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] > 0)
            .collect();
        assert!(
            !visible_pixels.is_empty(),
            "tray icon must contain visible pixels"
        );
        #[cfg(target_os = "macos")]
        {
            assert_eq!((icon.width(), icon.height()), (44, 44));
            assert!(
                visible_pixels
                    .iter()
                    .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0),
                "macOS menu bar template icon must contain pure black RGB with alpha mask only"
            );
        }
    }
}
