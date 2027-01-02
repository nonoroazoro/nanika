mod keyboard_layout;
pub use keyboard_layout::keyboard_layout_labels;
mod fatal_error;
mod filesystem;
pub(crate) mod hotkey_timing;
mod instance;
pub(crate) mod process_launch;
pub(crate) mod process_launcher;
#[path = "ProcessTree.rs"]
mod process_tree;
mod reveal;
#[path = "SingleInstance.rs"]
mod single_instance;
pub(crate) mod startup;
pub(crate) mod system_action;

pub use fatal_error::report as report_fatal_error;
pub use filesystem::{
    atomic_replace, companion_executable, make_executable, open_nonblocking_regular_file,
    open_regular_file
};
pub use instance::{acquire as acquire_instance, signal_activate};
pub use process_tree::{ProcessTree, configure_process_command};
pub use single_instance::SingleInstance;
pub(crate) use startup::{set_enabled as set_startup_enabled, status as startup_status};

/// Current native clipboard sequence used to distinguish host writes from external copies.
pub fn clipboard_revision() -> u64 {
    u64::from(unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() })
}

/// Compare the native 32-bit clipboard sequence while preserving wraparound behavior.
pub fn clipboard_revision_is_after(candidate: u64, baseline: u64) -> bool {
    let distance = (candidate as u32).wrapping_sub(baseline as u32);
    distance != 0 && distance < (1_u32 << 31)
}

pub const fn target_platform() -> crate::TargetPlatform {
    crate::TargetPlatform::Windows
}

/// Windows writes no implicit AppKit/Foundation state outside explicit WebView data directories.
pub fn suppress_implicit_os_state() {}

/// Returns the native notification-area small icon edge in physical pixels (`SM_CXSMICON`).
pub fn system_tray_icon_size() -> u32 {
    let raw = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
            windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON
        )
    };
    u32::try_from(raw).ok().filter(|&px| px >= 16).unwrap_or(32)
}

/// Package target for this artifact, or an explicit unsupported architecture.
pub fn target_triple() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64-pc-windows-msvc",
        _ => "unsupported"
    }
}

pub(crate) mod file_icon;

pub(crate) mod clipboard;

#[path = "ClipboardOwner.rs"]
mod clipboard_owner;
use clipboard_owner::ClipboardOwner;

mod application_identity;

#[path = "LanguageChangeObserver.rs"]
mod language_change_observer;
pub use language_change_observer::LanguageChangeObserver;

pub(crate) use filesystem::validate_executable_candidate;

mod executable_search;
pub(crate) use executable_search::{
    executable_fallback_directories, executable_names, login_shell, shell_lookup_command
};

mod motion;
pub use motion::prefers_reduced_motion;

/// Returns `false` on Windows (Finder Alias is macOS-specific).
pub fn is_finder_alias(_path: &std::path::Path) -> bool {
    false
}

/// Returns `true` when `path` is a Windows Shell Namespace / `desktop.ini` special directory
/// (or cannot be inspected safely).
pub fn is_package_directory(path: &std::path::Path) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

    let Ok(metadata) = std::fs::metadata(path) else {
        return true;
    };
    let attrs = metadata.file_attributes();
    (attrs & (FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY)) != 0
        && path.join("desktop.ini").exists()
}
