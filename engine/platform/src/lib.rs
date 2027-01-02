//! Shared platform services backed by the native adapter selected for this artifact.

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
compile_error!("Nanika release targets are macOS 13+ and Windows 10+ only");

#[cfg(target_os = "macos")]
#[path = "adapters/macos/mod.rs"]
#[allow(unsafe_code)]
mod adapter;
#[cfg(target_os = "windows")]
#[path = "adapters/windows/mod.rs"]
#[allow(unsafe_code)]
mod adapter;

#[cfg(target_os = "macos")]
pub use adapter::is_finder_alias_fd;
pub use adapter::{
    LanguageChangeObserver, ProcessTree, SingleInstance, acquire_instance, atomic_replace,
    clipboard_revision, clipboard_revision_is_after, companion_executable,
    configure_process_command, is_finder_alias, is_package_directory, keyboard_layout_labels,
    make_executable, open_nonblocking_regular_file, open_regular_file, prefers_reduced_motion,
    report_fatal_error, signal_activate, suppress_implicit_os_state, target_platform,
    target_triple
};
pub(crate) use adapter::{set_startup_enabled, startup_status};

#[path = "contracts/InstanceRole.rs"]
mod instance_role;
pub use instance_role::*;
#[path = "contracts/PlatformError.rs"]
mod platform_error;
pub use platform_error::*;
#[path = "contracts/PlatformEvent.rs"]
mod platform_event;
pub use platform_event::*;
#[path = "contracts/TargetPlatform.rs"]
mod target_platform;
pub use target_platform::TargetPlatform;
#[path = "contracts/PngResourceError.rs"]
mod png_resource_error;
pub use png_resource_error::*;
#[path = "contracts/StartupStatus.rs"]
mod startup_status;
pub use startup_status::*;
/// Resolve the current user's home directory.
pub fn home_dir() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|base| base.home_dir().to_path_buf())
}

/// Resolve an OS-ephemeral per-user runtime directory scoped to `scope` outside persistent user data.
pub fn ephemeral_runtime_dir(scope: &std::path::Path) -> std::path::PathBuf {
    let hash = scope_path_hash(scope);
    #[cfg(unix)]
    let dir_name = format!("nanika-runtime-{}-{hash:016x}", unsafe { libc::geteuid() });
    #[cfg(not(unix))]
    let dir_name = format!("nanika-runtime-{hash:016x}");
    std::env::temp_dir().join(dir_name)
}

pub(crate) fn scope_path_hash(scope: &std::path::Path) -> u64 {
    use std::path::{Component, Prefix};

    let normalized = _normalize_scope_path(scope);
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut push_bytes = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= u64::from(b'\0');
        hash = hash.wrapping_mul(0x100000001b3);
    };
    for component in normalized.components() {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::VerbatimDisk(drive) | Prefix::Disk(drive) => {
                    let text = format!("{}:", (drive as char).to_ascii_lowercase());
                    push_bytes(text.as_bytes());
                }
                Prefix::VerbatimUNC(server, share) | Prefix::UNC(server, share) => {
                    let server = server.to_string_lossy().to_lowercase();
                    let share = share.to_string_lossy().to_lowercase();
                    push_bytes(format!(r"\\{server}\{share}").as_bytes());
                }
                Prefix::Verbatim(name) | Prefix::DeviceNS(name) => {
                    let text = name.to_string_lossy().to_lowercase();
                    push_bytes(text.as_bytes());
                }
            },
            other => {
                let text = if cfg!(windows) {
                    other.as_os_str().to_string_lossy().to_lowercase()
                } else {
                    other.as_os_str().to_string_lossy().into_owned()
                };
                push_bytes(text.as_bytes());
            }
        }
    }
    hash
}
#[path = "shared/BoundedWorker.rs"]
mod bounded_worker;
pub(crate) use bounded_worker::BoundedWorker;
#[path = "shared/HotkeyTimingObserver.rs"]
mod hotkey_timing_observer;
pub use hotkey_timing_observer::HotkeyTimingObserver;
#[path = "shared/ClipboardService.rs"]
mod clipboard_service;
pub use clipboard_service::*;
#[path = "shared/ClipboardServiceCommand.rs"]
mod clipboard_service_command;
pub(crate) use clipboard_service_command::*;
#[path = "shared/SystemActionService.rs"]
mod system_action_service;
pub use system_action_service::SystemActionService;
#[path = "shared/StartupCommand.rs"]
mod startup_command;
pub(crate) use startup_command::*;
#[path = "shared/StartupService.rs"]
mod startup_service;
pub use startup_service::*;
#[path = "shared/LauncherCommand.rs"]
mod launcher_command;
pub(crate) use launcher_command::*;
#[path = "shared/ProcessLauncher.rs"]
mod process_launcher;
pub use process_launcher::*;
#[path = "shared/PngResource.rs"]
mod png_resource;
pub use png_resource::*;
#[path = "shared/hotkey_timing.rs"]
mod hotkey_timing;
pub use hotkey_timing::*;
#[path = "shared/system_locale.rs"]
mod system_locale;
pub use system_locale::*;
#[path = "shared/process_launch.rs"]
mod process_launch;

#[cfg(test)]
#[path = "../tests/shared/hotkey_timing.rs"]
mod hotkey_timing_tests;
#[cfg(test)]
#[path = "../tests/shared/PngResource.rs"]
mod png_resource_tests;

#[path = "shared/IconNormalizer.rs"]
mod icon_normalizer;
pub use icon_normalizer::normalize_icon_rgba;
#[path = "shared/FileIconCache.rs"]
mod file_icon_cache;
#[path = "shared/image_resize.rs"]
mod image_resize;
#[cfg(any(target_os = "windows", test))]
#[path = "adapters/windows/alpha_recovery.rs"]
mod windows_alpha_recovery;
pub use file_icon_cache::FileIconCache;

#[path = "shared/file_icon.rs"]
mod file_icon;
pub use file_icon::{file_icon_pixels, shell_file_icon_pixels, windows_application_icon_pixels};

#[cfg(test)]
#[path = "../tests/shared/IconNormalizer.rs"]
mod icon_normalizer_tests;

#[cfg(test)]
#[path = "../tests/shared/image_resize.rs"]
mod image_resize_tests;

#[cfg(test)]
#[path = "../tests/adapters/windows/alpha_recovery.rs"]
mod windows_alpha_recovery_tests;

#[cfg(test)]
#[path = "../tests/shared/FileIconCache.rs"]
mod file_icon_cache_tests;

#[path = "shared/PreparedClipboardContent.rs"]
mod prepared_clipboard_content;
pub(crate) use prepared_clipboard_content::PreparedClipboardContent;

#[path = "shared/ClipboardWriteBudget.rs"]
mod clipboard_write_budget;
pub(crate) use clipboard_write_budget::ClipboardWriteBudget;

#[path = "shared/ClipboardWritePermit.rs"]
mod clipboard_write_permit;
pub(crate) use clipboard_write_permit::ClipboardWritePermit;

#[path = "shared/PreparedClipboardWrite.rs"]
mod prepared_clipboard_write;
pub use prepared_clipboard_write::PreparedClipboardWrite;

#[path = "contracts/ExecutableCandidate.rs"]
mod executable_candidate;
pub use executable_candidate::ExecutableCandidate;

#[cfg(test)]
#[path = "../tests/contracts/ExecutableCandidate.rs"]
mod executable_candidate_tests;

#[path = "shared/executable_search.rs"]
mod executable_search;
pub use executable_search::{executable_search_paths, executable_shell_lookup};

#[cfg(test)]
#[path = "../tests/shared/executable_search.rs"]
mod executable_search_tests;

#[path = "contracts/ShellExecutable.rs"]
mod shell_executable;
pub use shell_executable::ShellExecutable;

#[cfg(test)]
#[path = "../tests/contracts/ShellExecutable.rs"]
mod shell_executable_tests;

#[path = "shared/ProcessProbe.rs"]
mod process_probe;
pub use process_probe::ProcessProbe;

#[path = "shared/ResolvedExecutable.rs"]
mod resolved_executable;
pub use resolved_executable::ResolvedExecutable;

#[path = "shared/ExecutableResolution.rs"]
mod executable_resolution;
pub use executable_resolution::ExecutableResolution;

#[path = "shared/ExecutableResolver.rs"]
mod executable_resolver;
pub use executable_resolver::ExecutableResolver;

fn _normalize_scope_path(path: &std::path::Path) -> std::path::PathBuf {
    let lexical = _lexical_normalize_absolute(path);
    let mut existing = Some(lexical.as_path());
    let mut tail = Vec::new();
    while let Some(candidate) = existing {
        if let Ok(canonical) = std::fs::canonicalize(candidate) {
            let mut normalized = canonical;
            for component in tail.into_iter().rev() {
                normalized.push(component);
            }
            return normalized;
        }
        let Some(name) = candidate.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        existing = candidate.parent();
    }
    lexical
}

fn _lexical_normalize_absolute(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;

    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut normalized = std::path::PathBuf::new();
    for component in abs.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    normalized.components().next_back(),
                    Some(Component::Prefix(_) | Component::RootDir) | None
                ) {
                    normalized.pop();
                }
            }
            other => normalized.push(other.as_os_str())
        }
    }
    normalized
}
