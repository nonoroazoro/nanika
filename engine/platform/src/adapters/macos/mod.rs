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

/// Resolve macOS product roots using the application name rather than the bundle identifier.
pub fn product_paths(product_name: &str) -> Option<crate::ProductPaths> {
    let base = directories::BaseDirs::new()?;
    Some(crate::ProductPaths::new(
        base.data_local_dir().join(product_name),
        base.cache_dir().join(product_name)
    ))
}

/// Current native pasteboard revision used to distinguish host writes from external copies.
pub fn clipboard_revision() -> u64 {
    use objc2_app_kit::NSPasteboard;

    NSPasteboard::generalPasteboard().changeCount() as u64
}

/// Compare opaque pasteboard revisions while preserving wraparound behavior.
pub fn clipboard_revision_is_after(candidate: u64, baseline: u64) -> bool {
    let distance = candidate.wrapping_sub(baseline);
    distance != 0 && distance < (1_u64 << 63)
}

pub const fn target_platform() -> crate::TargetPlatform {
    crate::TargetPlatform::Macos
}

/// Package target for this artifact, or an explicit unsupported architecture.
pub fn target_triple() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "aarch64-apple-darwin",
        "x86_64" => "x86_64-apple-darwin",
        _ => "unsupported"
    }
}

pub(crate) mod file_icon;

pub(crate) mod clipboard;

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
