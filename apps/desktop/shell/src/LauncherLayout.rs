use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering}
};

use nanika_host::PreferredWindowSize;
use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};

/// Native geometry is applied only when the host preset changes or the launcher is restored.
#[derive(Default)]
pub(crate) struct LauncherLayout {
    _applied: Mutex<Option<PreferredWindowSize>>,
    _generation: Arc<AtomicU64>,
    _spring: Arc<Mutex<crate::resize_spring::ResizeSpring>>
}

impl LauncherLayout {
    pub(crate) fn needs_update(&self, preferred: PreferredWindowSize) -> bool {
        *self
            ._applied
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            != Some(preferred)
    }

    pub(crate) fn retry_failed(&self) {
        *self
            ._applied
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }

    pub(crate) fn apply(
        &self,
        window: &tauri::WebviewWindow,
        preferred: PreferredWindowSize,
        restoring: bool
    ) -> Result<Option<async_channel::Receiver<Result<(), String>>>, String> {
        if !restoring && !self.needs_update(preferred) {
            return Ok(None);
        }
        let primary = window
            .primary_monitor()
            .map_err(|error| error.to_string())?;
        let monitor = if restoring {
            let pointer = window
                .cursor_position()
                .map_err(|error| error.to_string())?;
            let (x, y) = _monitor_lookup_point(
                pointer,
                primary.as_ref().map(|monitor| monitor.scale_factor())
            );
            window.monitor_from_point(x, y)
        } else {
            window.current_monitor()
        }
        .map_err(|error| error.to_string())?;
        let monitor = match monitor {
            Some(monitor) => monitor,
            None => primary.ok_or_else(|| "launcher monitor is unavailable".to_owned())?
        };
        let anchor = if restoring {
            None
        } else {
            Some((
                window.outer_position().map_err(|error| error.to_string())?,
                window.inner_size().map_err(|error| error.to_string())?
            ))
        };
        let work = monitor.work_area();
        let target_scale = monitor.scale_factor();
        let (position, size) = _frame(preferred, work.position, work.size, target_scale, anchor);
        let generation = self._generation.fetch_add(1, Ordering::AcqRel) + 1;
        let completion = if !restoring
            && !nanika_platform::prefers_reduced_motion()
            && let Some(from) = anchor
        {
            Some(crate::window_transition::start(
                window.clone(),
                from,
                (position, size),
                Arc::clone(&self._generation),
                generation,
                Arc::clone(&self._spring)
            )?)
        } else {
            self._spring
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .reset([
                    position.x as f64,
                    position.y as f64,
                    size.width as f64,
                    size.height as f64
                ]);
            _apply_geometry(window, position, size, target_scale)?;
            None
        };
        *self
            ._applied
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(preferred);
        Ok(completion)
    }
}

fn _frame(
    preferred: PreferredWindowSize,
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    scale: f64,
    anchor: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let (width, height) = match preferred {
        PreferredWindowSize::Compact => (760.0, 520.0),
        PreferredWindowSize::Expanded => (960.0, 720.0)
    };
    // The work area excludes the menu bar, Dock and taskbar. Leave a comfortable outer gutter.
    let gutter = 24.0 * scale;
    let available_width = f64::from(work_size.width.max(1));
    let available_height = f64::from(work_size.height.max(1));
    let inset_x = gutter.min((available_width - 1.0).max(0.0) / 2.0);
    let inset_y = gutter.min((available_height - 1.0).max(0.0) / 2.0);
    let width = (width * scale)
        .min(available_width - 2.0 * inset_x)
        .max(1.0)
        .floor();
    let height = (height * scale)
        .min(available_height - 2.0 * inset_y)
        .max(1.0)
        .floor();
    let left = f64::from(work_position.x);
    let top = f64::from(work_position.y);
    let center = anchor
        .map(|(position, size)| {
            (
                f64::from(position.x) + f64::from(size.width) / 2.0,
                f64::from(position.y) + f64::from(size.height) / 2.0
            )
        })
        .unwrap_or((left + available_width / 2.0, top + available_height / 2.0));
    let x =
        (center.0 - width / 2.0).clamp(left + inset_x, left + available_width - inset_x - width);
    let y =
        (center.1 - height / 2.0).clamp(top + inset_y, top + available_height - inset_y - height);
    (
        PhysicalPosition::new(x.round() as i32, y.round() as i32),
        PhysicalSize::new(width as u32, height as u32)
    )
}

/// On macOS, tao's `cursor_position` returns physical coordinates scaled by the primary monitor,
/// whereas `monitor_from_point` forwards coordinates directly to `CGDisplayBounds` (logical points).
fn _monitor_lookup_point(pointer: PhysicalPosition<f64>, primary_scale: Option<f64>) -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        let scale = primary_scale
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(1.0);
        (pointer.x / scale, pointer.y / scale)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = primary_scale;
        (pointer.x, pointer.y)
    }
}

fn _logical_frame(
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    target_scale: f64
) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    let scale = if target_scale.is_finite() && target_scale > 0.0 {
        target_scale
    } else {
        1.0
    };
    (
        LogicalPosition::new(f64::from(position.x) / scale, f64::from(position.y) / scale),
        LogicalSize::new(
            f64::from(size.width) / scale,
            f64::from(size.height) / scale
        )
    )
}

fn _apply_geometry(
    window: &tauri::WebviewWindow,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    target_scale: f64
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // Avoid tao dividing physical target coordinates by the window's previous monitor scale.
        let (logical_position, logical_size) = _logical_frame(position, size, target_scale);
        window
            .set_size(logical_size)
            .map_err(|error| error.to_string())?;
        window
            .set_position(logical_position)
            .map_err(|error| error.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = target_scale;
        window.set_size(size).map_err(|error| error.to_string())?;
        window
            .set_position(position)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "../tests/LauncherLayout.rs"]
mod tests;
