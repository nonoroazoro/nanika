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

/// Returns the @2x Retina menu-bar template icon edge in physical pixels.
pub const fn system_tray_icon_size() -> u32 {
    44
}

/// Prevents AppKit and Foundation from writing implicit `Saved Application State` or `NSURLCache`
/// directories under `~/Library` before user onboarding commits.
pub fn suppress_implicit_os_state() {
    use objc2::AnyThread;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSNumber, NSURLCache, NSUserDefaults, ns_string};

    let disabled = NSNumber::numberWithBool(false);
    let enabled = NSNumber::numberWithBool(true);
    let defaults = NSDictionary::from_slices(
        &[
            ns_string!("NSQuitAlwaysKeepsWindows"),
            ns_string!("ApplePersistenceIgnoreState")
        ],
        &[
            AsRef::<AnyObject>::as_ref(&*disabled),
            AsRef::<AnyObject>::as_ref(&*enabled)
        ]
    );
    unsafe {
        NSUserDefaults::standardUserDefaults().registerDefaults(&defaults);
    }
    let cache = NSURLCache::initWithMemoryCapacity_diskCapacity_directoryURL(
        NSURLCache::alloc(),
        0,
        0,
        None
    );
    NSURLCache::setSharedURLCache(&cache);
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

/// Returns `true` when `path` is a macOS Finder Alias (or cannot be inspected safely).
pub fn is_finder_alias(path: &std::path::Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    let mut buf = [0u8; _FINDER_INFO_LEN];
    let rc = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            c"com.apple.FinderInfo".as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            libc::XATTR_NOFOLLOW
        )
    };
    _finder_info_flag_from_xattr(rc, &buf, _K_IS_ALIAS)
}

/// Returns `true` when the open file descriptor refers to a macOS Finder Alias (or cannot be inspected safely).
pub fn is_finder_alias_fd(fd: std::os::fd::RawFd) -> bool {
    let mut buf = [0u8; _FINDER_INFO_LEN];
    let rc = unsafe {
        libc::fgetxattr(
            fd,
            c"com.apple.FinderInfo".as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            0
        )
    };
    _finder_info_flag_from_xattr(rc, &buf, _K_IS_ALIAS)
}

/// Returns `true` when `path` is a macOS bundle/package directory (or cannot be inspected safely).
pub fn is_package_directory(path: &std::path::Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    if path.join("Contents").join("Info.plist").exists() {
        return true;
    }
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    let mut buf = [0u8; _FINDER_INFO_LEN];
    let rc = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            c"com.apple.FinderInfo".as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            libc::XATTR_NOFOLLOW
        )
    };
    if _finder_info_flag_from_xattr(rc, &buf, _K_HAS_BUNDLE) {
        return true;
    }
    _is_cfurl_package(path)
}

const _K_IS_ALIAS: u16 = 0x8000;
const _K_HAS_BUNDLE: u16 = 0x2000;
const _FINDER_INFO_LEN: usize = 32;

fn _finder_info_flag_from_xattr(
    rc: libc::ssize_t,
    buf: &[u8; _FINDER_INFO_LEN],
    mask: u16
) -> bool {
    if rc < 0 {
        return !matches!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ENOATTR | libc::ENOTSUP)
        );
    }
    if (rc as usize) < 10 {
        return false;
    }
    let flags = u16::from_be_bytes([buf[8], buf[9]]);
    (flags & mask) != 0
}

fn _is_cfurl_package(path: &std::path::Path) -> bool {
    use objc2_core_foundation::{CFBoolean, CFRetained, CFType, CFURL, kCFURLIsPackageKey};
    use std::ptr::NonNull;

    let Some(url) = CFURL::from_file_path(path) else {
        return true;
    };
    let mut value: *const CFType = std::ptr::null();
    let ok = unsafe {
        url.resource_property_for_key(
            kCFURLIsPackageKey,
            (&raw mut value).cast(),
            std::ptr::null_mut()
        )
    };
    if !ok {
        return true;
    }
    if value.is_null() {
        return false;
    }
    let retained = unsafe { CFRetained::from_raw(NonNull::new_unchecked(value as *mut CFType)) };
    retained
        .downcast::<CFBoolean>()
        .is_ok_and(|flag| flag.as_bool())
}
