use std::io::Cursor;

use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[cfg(target_os = "macos")]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../icons/tray-template.png");
#[cfg(not(target_os = "macos"))]
const FALLBACK_TRAY_PNG: &[u8] = include_bytes!("../../icons/32x32.png");

/// Registers native menu items (and macOS app menu bar shortcuts) before the tray icon is shown.
pub(crate) fn prepare_menus(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    if app
        .try_state::<crate::localization::NativeLocalization>()
        .is_some()
    {
        return Ok(());
    }
    let localization = app
        .state::<crate::settings::HostSettings>()
        .snapshot()
        .localization;
    let label = |id| crate::localization::host_resources::format(localization.locale, id, 128);
    let open = MenuItem::with_id(app, "open", label("tray-open")?, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", label("tray-quit")?, true, None::<&str>)?;
    app.on_menu_event(|app, event| match event.id.as_ref() {
        "open" => {
            if let Err(error) = super::window_control::request_launcher_visibility(
                app,
                super::LauncherVisibilityAction::Show
            ) {
                tracing::error!(%error, "menu command could not show launcher");
            }
        }
        "quit" => app.exit(0),
        _ => {}
    });
    #[cfg(target_os = "macos")]
    super::application_menu::install(app, &quit)?;
    let native = crate::localization::NativeLocalization::new(open, quit);
    native.apply(app, localization)?;
    app.manage(native);
    Ok(())
}

pub(crate) fn install(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    prepare_menus(app)?;
    if app.tray_by_id("nanika").is_none() {
        let (open, quit) = app
            .state::<crate::localization::NativeLocalization>()
            .menu_items();
        let separator = PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&open, &separator, &quit])?;

        let builder = TrayIconBuilder::with_id("nanika").tooltip("Nanika");
        #[cfg(target_os = "macos")]
        let builder = builder.icon_templated(_tray_icon()?);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.icon(_tray_icon()?);
        let builder = builder
            .menu(&menu)
            .show_menu_on_left_click(false)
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
    }
    app.state::<crate::localization::NativeLocalization>()
        .apply(
            app,
            app.state::<crate::settings::HostSettings>()
                .snapshot()
                .localization
        )?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn _tray_icon() -> Result<tauri::image::Image<'static>, String> {
    _decode_png_rgba(TRAY_ICON_PNG)
}

#[cfg(not(target_os = "macos"))]
fn _tray_icon() -> Result<tauri::image::Image<'static>, String> {
    let size = crate::adapters::system_tray_icon_size();
    tauri::image::Image::from_app_icon_resource(size)
        .map_err(|error| error.to_string())
        .or_else(|_| _decode_png_rgba(FALLBACK_TRAY_PNG))
}

fn _decode_png_rgba(png_bytes: &[u8]) -> Result<tauri::image::Image<'static>, String> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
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
    use super::_tray_icon;

    #[test]
    fn tray_icon_decodes_cleanly_and_satisfies_template_contract() {
        let icon = _tray_icon().expect("bundled tray icon must decode");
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
        #[cfg(not(target_os = "macos"))]
        {
            for dpi_edge in [16_u32, 20, 24, 28, 32, 36, 40, 48, 64, 128, 256] {
                let exact = tauri::image::Image::from_app_icon_resource(dpi_edge)
                    .expect("embedded icon.ico resource must load each DPI size");
                assert_eq!((exact.width(), exact.height()), (dpi_edge, dpi_edge));
            }
        }
    }
}
