mod keyboard_layout;
pub use keyboard_layout::keyboard_layout_labels;
mod fatal_error;
mod filesystem;
pub(crate) mod hotkey_timing;
#[path = "HotkeyTimingObserver.rs"]
mod hotkey_timing_observer;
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
pub use filesystem::{atomic_replace, companion_executable, make_executable, open_regular_file};
pub use hotkey_timing_observer::HotkeyTimingObserver;
pub use instance::{acquire as acquire_instance, signal_activate};
pub use process_tree::{ProcessTree, configure_process_command};
pub use single_instance::SingleInstance;
pub(crate) use startup::{set_enabled as set_startup_enabled, status as startup_status};

/// Resolve Windows product roots without exposing the bundle identifier in user paths.
pub fn product_paths(product_name: &str) -> Option<crate::ProductPaths> {
    let base = directories::BaseDirs::new()?;
    let app_data_root = base.data_local_dir().join(product_name);
    let cache_root = app_data_root.join("cache");
    Some(crate::ProductPaths::new(app_data_root, cache_root))
}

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
