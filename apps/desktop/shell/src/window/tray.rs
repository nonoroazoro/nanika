use std::io::Cursor;

use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[cfg(target_os = "macos")]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../../icons/tray-template.png");
#[cfg(not(target_os = "macos"))]
const WINDOWS_APP_ICO: &[u8] = include_bytes!("../../icons/icon.ico");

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
    if app.tray_by_id("nanika").is_some() {
        return Ok(());
    }
    let (open, quit) = app
        .state::<crate::localization::NativeLocalization>()
        .menu_items();
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;

    let builder = TrayIconBuilder::with_id("nanika").tooltip("Nanika");
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tray_icon()?);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(tray_icon()?);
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
    Ok(())
}

#[cfg(target_os = "macos")]
fn tray_icon() -> Result<tauri::image::Image<'static>, String> {
    _decode_png_rgba(TRAY_ICON_PNG)
}

#[cfg(not(target_os = "macos"))]
fn tray_icon() -> Result<tauri::image::Image<'static>, String> {
    _windows_tray_icon_for_size(nanika_platform::system_tray_icon_size())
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

#[cfg(not(target_os = "macos"))]
fn _windows_tray_icon_for_size(target_px: u32) -> Result<tauri::image::Image<'static>, String> {
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    if WINDOWS_APP_ICO.len() < 6 {
        return Err("icon.ico header truncated".to_owned());
    }
    let reserved = u16::from_le_bytes([WINDOWS_APP_ICO[0], WINDOWS_APP_ICO[1]]);
    let icon_type = u16::from_le_bytes([WINDOWS_APP_ICO[2], WINDOWS_APP_ICO[3]]);
    let count = usize::from(u16::from_le_bytes([WINDOWS_APP_ICO[4], WINDOWS_APP_ICO[5]]));
    let table_end = 6_usize
        .checked_add(count.saturating_mul(16))
        .ok_or_else(|| "icon.ico directory overflow".to_owned())?;
    if reserved != 0 || icon_type != 1 || count == 0 || WINDOWS_APP_ICO.len() < table_end {
        return Err("invalid icon.ico directory header".to_owned());
    }

    let mut best_ge: Option<(u32, &[u8])> = None;
    let mut largest: Option<(u32, &[u8])> = None;
    for index in 0..count {
        let entry = &WINDOWS_APP_ICO[6 + index * 16..6 + (index + 1) * 16];
        let width = if entry[0] == 0 {
            256
        } else {
            u32::from(entry[0])
        };
        let height = if entry[1] == 0 {
            256
        } else {
            u32::from(entry[1])
        };
        if width != height {
            continue;
        }
        let size = usize::try_from(u32::from_le_bytes([
            entry[8], entry[9], entry[10], entry[11]
        ]))
        .map_err(|_| "icon.ico frame size overflow".to_owned())?;
        let offset = usize::try_from(u32::from_le_bytes([
            entry[12], entry[13], entry[14], entry[15]
        ]))
        .map_err(|_| "icon.ico frame offset overflow".to_owned())?;
        let payload = offset
            .checked_add(size)
            .and_then(|end| WINDOWS_APP_ICO.get(offset..end))
            .ok_or_else(|| "icon.ico frame out of bounds".to_owned())?;

        if width >= target_px && best_ge.is_none_or(|(best_w, _)| width < best_w) {
            best_ge = Some((width, payload));
        }
        if largest.is_none_or(|(max_w, _)| width > max_w) {
            largest = Some((width, payload));
        }
    }

    let (edge, payload) = best_ge
        .or(largest)
        .ok_or_else(|| "icon.ico contains no square frames".to_owned())?;
    if payload.starts_with(PNG_SIGNATURE) {
        return _decode_png_rgba(payload);
    }

    // Standard 32-bpp uncompressed BITMAPINFOHEADER DIB stored bottom-up in BGRA order.
    if payload.len() < 40 {
        return Err("icon.ico DIB header truncated".to_owned());
    }
    let header_size = usize::try_from(u32::from_le_bytes([
        payload[0], payload[1], payload[2], payload[3]
    ]))
    .map_err(|_| "icon.ico DIB header size invalid".to_owned())?;
    let bpp = u16::from_le_bytes([payload[14], payload[15]]);
    let compression = u32::from_le_bytes([payload[16], payload[17], payload[18], payload[19]]);
    let row_bytes = usize::try_from(edge)
        .map_err(|_| "icon.ico edge overflow".to_owned())?
        .saturating_mul(4);
    let xor_bytes = row_bytes.saturating_mul(edge as usize);
    if header_size < 40
        || bpp != 32
        || compression != 0
        || payload.len() < header_size.saturating_add(xor_bytes)
    {
        return Err("icon.ico DIB must be uncompressed 32-bpp BGRA".to_owned());
    }

    let xor = &payload[header_size..header_size + xor_bytes];
    let mut rgba = Vec::with_capacity(xor_bytes);
    for row in (0..edge as usize).rev() {
        let src = &xor[row * row_bytes..(row + 1) * row_bytes];
        for bgra in src.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], bgra[3]]);
        }
    }
    Ok(tauri::image::Image::new_owned(rgba, edge, edge))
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
        #[cfg(not(target_os = "macos"))]
        {
            for dpi_edge in [16_u32, 20, 24, 28, 32, 36, 40, 48, 64, 128, 256] {
                let exact = super::_windows_tray_icon_for_size(dpi_edge)
                    .expect("each Windows DPI icon frame must decode");
                assert_eq!(
                    (exact.width(), exact.height()),
                    (dpi_edge, dpi_edge),
                    "icon.ico must provide an exact 1:1 pixel frame for {dpi_edge}px DPI"
                );
            }
        }
    }
}
