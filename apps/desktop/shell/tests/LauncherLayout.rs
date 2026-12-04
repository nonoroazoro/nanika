use super::_frame;
use nanika_host::PreferredWindowSize::{Compact, Expanded};
use tauri::{PhysicalPosition, PhysicalSize};

#[test]
fn presets_fit_the_work_area_at_native_scale() {
    let origin = PhysicalPosition::new(0, 0);
    let work = PhysicalSize::new(2560, 1600);
    let (position, size) = _frame(Expanded, origin, work, 2.0, None);
    assert_eq!(size, PhysicalSize::new(1920, 1440));
    assert_eq!(position, PhysicalPosition::new(320, 80));
    let (_, size) = _frame(Compact, origin, work, 2.0, None);
    assert_eq!(size, PhysicalSize::new(1520, 1040));
}

#[test]
fn small_and_negative_coordinate_work_areas_bound_the_entire_frame() {
    let origin = PhysicalPosition::new(-800, 40);
    let work = PhysicalSize::new(800, 600);
    let (position, size) = _frame(Expanded, origin, work, 1.0, None);
    assert_eq!(position, PhysicalPosition::new(-776, 64));
    assert_eq!(size, PhysicalSize::new(752, 552));
    let (position, size) = _frame(Expanded, origin, PhysicalSize::new(1, 1), 2.0, None);
    assert_eq!(position, origin);
    assert_eq!(size, PhysicalSize::new(1, 1));
}

#[test]
fn entering_and_leaving_expanded_views_preserves_the_window_center() {
    let origin = PhysicalPosition::new(0, 0);
    let work = PhysicalSize::new(1920, 1080);
    let compact = _frame(Compact, origin, work, 1.0, None);
    let expanded = _frame(Expanded, origin, work, 1.0, Some(compact));
    assert_eq!(expanded.0, PhysicalPosition::new(480, 180));
    assert_eq!(_frame(Compact, origin, work, 1.0, Some(expanded)), compact);
    let (position, _) = _frame(
        Expanded,
        origin,
        work,
        1.0,
        Some((PhysicalPosition::new(1700, 900), compact.1))
    );
    assert_eq!(position, PhysicalPosition::new(936, 336));
}

#[test]
fn logical_frame_converts_using_target_monitor_scale_independently_of_previous_screen() {
    let (position, size) = super::_logical_frame(
        PhysicalPosition::new(320, 80),
        PhysicalSize::new(1920, 1440),
        2.0
    );
    assert_eq!(position, tauri::LogicalPosition::new(160.0, 40.0));
    assert_eq!(size, tauri::LogicalSize::new(960.0, 720.0));
    let (x, y) = super::_monitor_lookup_point(PhysicalPosition::new(2000.0, 1000.0), Some(2.0));
    #[cfg(target_os = "macos")]
    assert_eq!((x, y), (1000.0, 500.0));
    #[cfg(not(target_os = "macos"))]
    assert_eq!((x, y), (2000.0, 1000.0));
}
