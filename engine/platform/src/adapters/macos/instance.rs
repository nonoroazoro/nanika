use std::fs::OpenOptions;
use std::io::{ErrorKind, PipeReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::{InstanceRole, PlatformError, PlatformEvent, SingleInstance};

const LOCK_FILE: &str = "nanika.instance.lock";
const SOCKET_FILE: &str = "nanika.instance.sock";
const ACTIVATE_REQUEST: u8 = b'a';

pub fn acquire(_identity: &str, runtime_root: &Path) -> Result<InstanceRole, PlatformError> {
    let uid = unsafe { libc::geteuid() };
    let lock_path = runtime_root.join(LOCK_FILE);
    let mut lock_file = loop {
        _open_verified_runtime_dir(runtime_root, uid, true)?;
        let candidate = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&lock_path)?;
        let fd_meta = candidate.metadata()?;
        if fd_meta.uid() != uid {
            return Err(PlatformError::Message(
                "Instance lock file is not owned by the current user".to_owned()
            ));
        }
        if unsafe { libc::fchmod(candidate.as_raw_fd(), 0o600) } != 0 {
            return Err(PlatformError::Io(std::io::Error::last_os_error()));
        }
        if unsafe { libc::flock(candidate.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let error = std::io::Error::last_os_error();
            if matches!(error.kind(), ErrorKind::WouldBlock) {
                return Ok(InstanceRole::Secondary);
            }
            return Err(PlatformError::Io(error));
        }
        // Re-verify that the locked fd still corresponds to the live directory entry on disk.
        match std::fs::symlink_metadata(&lock_path) {
            Ok(path_meta)
                if !path_meta.file_type().is_symlink()
                    && path_meta.dev() == fd_meta.dev()
                    && path_meta.ino() == fd_meta.ino() =>
            {
                break candidate;
            }
            _ => continue
        }
    };

    lock_file.set_len(0)?;
    lock_file.write_all(&std::process::id().to_le_bytes())?;

    let activation_path = runtime_root.join(SOCKET_FILE);
    match std::fs::remove_file(&activation_path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(PlatformError::Io(error))
    }
    let socket = UnixDatagram::bind(&activation_path)?;
    socket.set_nonblocking(true)?;
    let (stop_read, stop_write) = std::io::pipe()?;
    let (events, event_receiver) = mpsc::channel();
    let event_thread = std::thread::Builder::new()
        .name("nanika-instance-events".to_owned())
        .spawn(move || _run_event_loop(socket, stop_read, events))?;

    Ok(InstanceRole::Primary(SingleInstance {
        events: Some(event_receiver),
        event_thread: Some(event_thread),
        stop_pipe: Some(stop_write),
        lock_file,
        lock_path,
        activation_path,
        runtime_root: runtime_root.to_path_buf()
    }))
}

pub fn signal_activate(
    _identity: &str,
    runtime_root: &Path,
    expected_pid: Option<u32>
) -> Result<(), PlatformError> {
    let uid = unsafe { libc::geteuid() };
    let path = runtime_root.join(SOCKET_FILE);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut request = [0; 5];
    request[0] = ACTIVATE_REQUEST;
    request[1..].copy_from_slice(&expected_pid.unwrap_or(0).to_le_bytes());
    loop {
        if let Ok(meta) = std::fs::symlink_metadata(runtime_root)
            && (meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != uid)
        {
            return Err(PlatformError::Message(
                "Runtime directory is invalid or not owned by the current user".to_owned()
            ));
        }
        match std::fs::symlink_metadata(&path) {
            Ok(meta) => {
                use std::os::unix::fs::FileTypeExt;
                if meta.file_type().is_symlink()
                    || !meta.file_type().is_socket()
                    || meta.uid() != uid
                {
                    return Err(PlatformError::Message(
                        "Runtime socket is invalid or not owned by the current user".to_owned()
                    ));
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(error) => return Err(PlatformError::Io(error))
        }
        let socket = UnixDatagram::unbound()?;
        match socket.connect(&path) {
            Ok(()) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(error) => return Err(PlatformError::Io(error))
        }
        _open_verified_runtime_dir(runtime_root, uid, false)?;
        if let Some(expected) = expected_pid {
            let mut lock_file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(runtime_root.join(LOCK_FILE))?;
            if lock_file.metadata()?.uid() != uid {
                return Err(PlatformError::Message(
                    "Instance lock file is not owned by the current user".to_owned()
                ));
            }
            let mut recorded = [0; 4];
            lock_file.read_exact(&mut recorded)?;
            if u32::from_le_bytes(recorded) != expected {
                return Err(PlatformError::Message(
                    "Activation target changed".to_owned()
                ));
            }
        }
        return match socket.send(&request) {
            Ok(5) => Ok(()),
            Ok(_) => Err(PlatformError::ActivationChannelClosed),
            Err(error) => Err(PlatformError::Io(error))
        };
    }
}

fn _open_verified_runtime_dir(
    runtime_root: &Path,
    uid: libc::uid_t,
    create: bool
) -> Result<(), PlatformError> {
    match std::fs::symlink_metadata(runtime_root) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(PlatformError::Message(
                    "Runtime directory must be a non-symlink directory".to_owned()
                ));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound && create => {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(runtime_root)?;
        }
        Err(error) => return Err(PlatformError::Io(error))
    }
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(runtime_root)?;
    let dir_meta = dir.metadata()?;
    if dir_meta.uid() != uid {
        return Err(PlatformError::Message(
            "Runtime directory is not owned by the current user".to_owned()
        ));
    }
    if create {
        if unsafe { libc::fchmod(dir.as_raw_fd(), 0o700) } != 0 {
            return Err(PlatformError::Io(std::io::Error::last_os_error()));
        }
    } else if dir_meta.mode() & 0o077 != 0 {
        return Err(PlatformError::Message(
            "Runtime directory must not be accessible to other users".to_owned()
        ));
    }
    Ok(())
}

fn _run_event_loop(
    socket: UnixDatagram,
    stop_read: PipeReader,
    events: mpsc::Sender<PlatformEvent>
) {
    let mut fds = [
        libc::pollfd {
            fd: socket.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0
        },
        libc::pollfd {
            fd: stop_read.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0
        }
    ];
    loop {
        if !_poll_activation_event(&mut fds) {
            break;
        }
        if fds[0].revents & libc::POLLIN != 0 && !_try_dispatch_activation(&socket, &events) {
            break;
        }
    }
}

fn _poll_activation_event(fds: &mut [libc::pollfd; 2]) -> bool {
    loop {
        fds[0].revents = 0;
        fds[1].revents = 0;
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if ready < 0 {
            if std::io::Error::last_os_error().kind() == ErrorKind::Interrupted {
                continue;
            }
            return false;
        }
        if fds[1].revents != 0 {
            return false;
        }
        if fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return false;
        }
        return true;
    }
}

fn _try_dispatch_activation(socket: &UnixDatagram, events: &mpsc::Sender<PlatformEvent>) -> bool {
    const MAX_DATAGRAMS_PER_POLL: usize = 16;
    for _ in 0..MAX_DATAGRAMS_PER_POLL {
        let mut request = [0; 6];
        match socket.recv(&mut request) {
            Ok(5) => {
                let target = u32::from_le_bytes(request[1..5].try_into().expect("four-byte PID"));
                if request[0] == ACTIVATE_REQUEST
                    && (target == 0 || target == std::process::id())
                    && events.send(PlatformEvent::Open).is_err()
                {
                    tracing::error!("single-instance event receiver closed during activation");
                    return false;
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => return true,
            Err(_) => return false
        }
    }
    true
}
