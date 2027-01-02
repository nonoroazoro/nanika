use std::ffi::OsStr;
use std::iter::once;
use std::os::windows::ffi::OsStrExt;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, PostMessageW, RegisterClassW, WM_APP, WNDCLASSW
};

use crate::{InstanceRole, PlatformError, PlatformEvent, SingleInstance};

const ACTIVATE_MESSAGE: u32 = WM_APP + 1;
const STOP_MESSAGE: u32 = WM_APP + 2;

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    word: usize,
    data: isize
) -> isize {
    unsafe { DefWindowProcW(window, message, word, data) }
}

pub fn acquire(
    identity: &str,
    runtime_root: &std::path::Path
) -> Result<InstanceRole, PlatformError> {
    let scoped = _scoped_identity(identity, runtime_root);
    let mutex_name = to_wide(&format!("Local\\{scoped}"));
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    if mutex.is_null() {
        return Err(os_error("CreateMutexW"));
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = windows_sys::Win32::Foundation::CloseHandle(mutex);
        }
        return Ok(InstanceRole::Secondary);
    }

    let (events, event_receiver) = mpsc::channel();
    let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
    let thread_identity = scoped;
    let event_thread = match std::thread::Builder::new()
        .name("nanika-instance-events".to_owned())
        .spawn(move || run_event_loop(&thread_identity, events, ready_sender))
    {
        Ok(thread) => thread,
        Err(error) => {
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(mutex);
            }
            return Err(PlatformError::Io(error));
        }
    };
    let activation_window = match ready_receiver.recv() {
        Ok(Ok(window)) => window,
        Ok(Err(error)) => {
            let _ = event_thread.join();
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(mutex);
            }
            return Err(error);
        }
        Err(_) => {
            let _ = event_thread.join();
            unsafe {
                let _ = windows_sys::Win32::Foundation::CloseHandle(mutex);
            }
            return Err(PlatformError::ActivationChannelClosed);
        }
    };

    Ok(InstanceRole::Primary(SingleInstance {
        events: Some(event_receiver),
        event_thread: Some(event_thread),
        mutex: mutex as isize,
        activation_window
    }))
}

pub fn signal_activate(
    identity: &str,
    runtime_root: &std::path::Path,
    expected_pid: Option<u32>
) -> Result<(), PlatformError> {
    let scoped = _scoped_identity(identity, runtime_root);
    let class_name = to_wide(&format!("{scoped}.activation"));
    let window_name = to_wide(&scoped);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let window = unsafe {
            FindWindowExW(
                HWND_MESSAGE,
                std::ptr::null_mut(),
                class_name.as_ptr(),
                window_name.as_ptr()
            )
        };
        if !window.is_null() {
            let mut pid = 0;
            if unsafe { GetWindowThreadProcessId(window, &mut pid) } == 0 {
                return Err(os_error("GetWindowThreadProcessId"));
            }
            if expected_pid.is_some_and(|expected| expected != pid) {
                return Err(PlatformError::Message(
                    "Activation target changed".to_owned()
                ));
            }
            if unsafe { PostMessageW(window, ACTIVATE_MESSAGE, pid as usize, 0) } != 0 {
                return Ok(());
            }
            return Err(os_error("PostMessageW"));
        }
        if Instant::now() >= deadline {
            return Err(PlatformError::Timeout("instance activation"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn stop(window: isize) {
    unsafe {
        let _ = PostMessageW(window as HWND, STOP_MESSAGE, 0, 0);
    }
}

fn run_event_loop(
    identity: &str,
    events: mpsc::Sender<PlatformEvent>,
    ready: mpsc::SyncSender<Result<isize, PlatformError>>
) {
    let window = match create_activation_window(identity) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(window as isize)).is_err() {
        unsafe {
            let _ = DestroyWindow(window);
        }
        return;
    }

    loop {
        let mut message = MSG::default();
        let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
        if result <= 0 || message.message == STOP_MESSAGE {
            break;
        }
        if message.message == ACTIVATE_MESSAGE
            && message.wParam == std::process::id() as usize
            && events.send(PlatformEvent::Open).is_err()
        {
            eprintln!("single-instance event receiver closed during activation");
            break;
        }
    }
    unsafe {
        let _ = DestroyWindow(window);
    }
}

fn create_activation_window(identity: &str) -> Result<HWND, PlatformError> {
    let class_name = to_wide(&format!("{identity}.activation"));
    let window_name = to_wide(identity);
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    if module.is_null() {
        return Err(os_error("GetModuleHandleW"));
    }
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: module,
        lpszClassName: class_name.as_ptr(),
        ..WNDCLASSW::default()
    };
    if unsafe { RegisterClassW(&window_class) } == 0 {
        let code = unsafe { GetLastError() };
        if code != ERROR_CLASS_ALREADY_EXISTS {
            return Err(PlatformError::OsCode {
                operation: "RegisterClassW",
                code
            });
        }
    }
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            module,
            std::ptr::null()
        )
    };
    if window.is_null() {
        return Err(os_error("CreateWindowExW"));
    }
    Ok(window)
}

fn _scoped_identity(identity: &str, runtime_root: &std::path::Path) -> String {
    format!("{identity}.{:016x}", crate::scope_path_hash(runtime_root))
}

fn to_wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(once(0)).collect()
}

fn os_error(operation: &'static str) -> PlatformError {
    PlatformError::OsCode {
        operation,
        code: unsafe { GetLastError() }
    }
}
