#[cfg(target_os = "macos")]
#[path = "input/macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "input/windows.rs"]
mod platform;

pub(crate) fn press(key: &str, expected_pid: Option<u32>) -> Result<Vec<u16>, String> {
    if key == "quit" && expected_pid.is_none() {
        return Err("Native quit requires an expected foreground process".into());
    }
    platform::press(key, expected_pid)
}

pub(crate) fn foreground_pid() -> Option<u32> {
    platform::foreground_pid()
}

pub(crate) fn wait_for_release(keys: &[u16]) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while let Some(key) = keys.iter().find(|key| platform::is_down(**key)) {
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "Native key {key} did not return to the released state"
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

fn _require_foreground(expected_pid: Option<u32>) -> Result<(), String> {
    if let Some(expected) = expected_pid
        && foreground_pid() != Some(expected)
    {
        return Err(format!(
            "Refusing native input: foreground process is not owned PID {expected}"
        ));
    }
    Ok(())
}
