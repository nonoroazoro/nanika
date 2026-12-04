use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering}
};
use std::time::{Duration, Instant};
use tauri::{Manager, PhysicalPosition, PhysicalSize};

type Frame = (PhysicalPosition<i32>, PhysicalSize<u32>);

/// One outstanding main-thread frame bounds the queue even under rendering load.
pub(crate) fn start(
    window: tauri::WebviewWindow,
    from: Frame,
    to: Frame,
    generation: Arc<AtomicU64>,
    expected: u64,
    spring: Arc<Mutex<crate::resize_spring::ResizeSpring>>
) -> Result<async_channel::Receiver<Result<(), String>>, String> {
    {
        let mut state = spring.lock().unwrap_or_else(|error| error.into_inner());
        let actual = [
            from.0.x as f64,
            from.0.y as f64,
            from.1.width as f64,
            from.1.height as f64
        ];
        // Preserve velocity only while continuing the geometry we last presented.
        if (0..4).any(|axis| (state.values[axis] - actual[axis]).abs() > 1.0) {
            state.reset(actual);
        }
        state.target = [
            to.0.x as f64,
            to.0.y as f64,
            to.1.width as f64,
            to.1.height as f64
        ];
    }
    let (complete, receiver) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("launcher-transition".into())
        .spawn(move || {
            let result = _run(window, to, generation, expected, spring);
            let _ = complete.send_blocking(result);
        })
        .map_err(|error| error.to_string())?;
    Ok(receiver)
}

fn _run(
    window: tauri::WebviewWindow,
    to: Frame,
    generation: Arc<AtomicU64>,
    expected: u64,
    spring: Arc<Mutex<crate::resize_spring::ResizeSpring>>
) -> Result<(), String> {
    let mut previous = Instant::now();
    loop {
        if generation.load(Ordering::Acquire) != expected {
            return Ok(());
        }
        let now = Instant::now();
        let elapsed = now.duration_since(previous).as_secs_f64();
        previous = now;
        let motion = Arc::clone(&spring);
        let target = window.clone();
        let owner = Arc::clone(&generation);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        window
            .app_handle()
            .run_on_main_thread(move || {
                let result: Result<bool, String> = (|| {
                    if owner.load(Ordering::Acquire) != expected {
                        return Ok(true);
                    }
                    let mut state = motion.lock().unwrap_or_else(|error| error.into_inner());
                    let finished = nanika_platform::prefers_reduced_motion()
                        || !target.is_visible().map_err(|error| error.to_string())?
                        || state.advance(elapsed);
                    let frame = if finished {
                        let destination = state.target;
                        state.reset(destination);
                        to
                    } else {
                        // Quantize edges together. Rounding position and size separately
                        // can make the opposite edge reverse by one pixel near rest.
                        let [left, top, right, bottom] = state.edges().map(f64::round);
                        (
                            PhysicalPosition::new(left as i32, top as i32),
                            PhysicalSize::new(
                                (right - left).max(1.0) as u32,
                                (bottom - top).max(1.0) as u32
                            )
                        )
                    };
                    // The spring tail often rounds to the same physical pixel for several
                    // samples. Do not send redundant resize notifications to the WebView.
                    if target.inner_size().map_err(|error| error.to_string())? != frame.1 {
                        target
                            .set_size(frame.1)
                            .map_err(|error| error.to_string())?;
                    }
                    if target.outer_position().map_err(|error| error.to_string())? != frame.0 {
                        target
                            .set_position(frame.0)
                            .map_err(|error| error.to_string())?;
                    }
                    Ok(finished)
                })();
                let _ = send.send(result);
            })
            .map_err(|error| error.to_string())?;
        if receive.recv().map_err(|error| error.to_string())?? {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}
