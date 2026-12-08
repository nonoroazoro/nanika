#[macro_use]
mod command_manifest;
pub(crate) mod commands;

#[cfg(all(test, feature = "typescript"))]
macro_rules! command_names_slice {
    ($($cmd:ident),+ $(,)?) => {
        &[$(stringify!($cmd)),+]
    };
}

macro_rules! build_invoke_handler {
    ($($cmd:ident),+ $(,)?) => {
        tauri::generate_handler![$(commands::$cmd),+]
    };
}

#[cfg(all(test, feature = "typescript"))]
pub(crate) const COMMAND_NAMES: &[&str] = for_each_shell_command!(command_names_slice);

pub(crate) fn invoke_handler()
-> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    for_each_shell_command!(build_invoke_handler)
}
