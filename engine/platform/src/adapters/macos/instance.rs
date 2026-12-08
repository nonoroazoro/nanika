use std::fs::OpenOptions;
use std::io::{ErrorKind, PipeReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::{InstanceRole, PlatformError, PlatformEvent, SingleInstance};

const LOCK_FILE: &str = "nanika.instance.lock";
const SOCKET_FILE: &str = "nanika.instance.sock";
const ACTIVATE_REQUEST: u8 = b'a';

pub fn acquire(_identity: &str, app_data_root: &Path) -> Result<InstanceRole, PlatformError> {
    std::fs::create_dir_all(app_data_root)?;
    let mut lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(app_data_root.join(LOCK_FILE))?;
    if unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        if matches!(error.kind(), ErrorKind::WouldBlock) {
            return Ok(InstanceRole::Secondary);
        }
        return Err(PlatformError::Io(error));
    }

    lock_file.set_len(0)?;
    lock_file.write_all(&std::process::id().to_le_bytes())?;

    let activation_path = app_data_root.join(SOCKET_FILE);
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
        activation_path
    }))
}

pub fn signal_activate(
    _identity: &str,
    app_data_root: &Path,
    expected_pid: Option<u32>
) -> Result<(), PlatformError> {
    let path = app_data_root.join(SOCKET_FILE);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut request = [0; 5];
    request[0] = ACTIVATE_REQUEST;
    request[1..].copy_from_slice(&expected_pid.unwrap_or(0).to_le_bytes());
    loop {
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
        if let Some(expected) = expected_pid {
            let mut recorded = [0; 4];
            std::fs::File::open(app_data_root.join(LOCK_FILE))?.read_exact(&mut recorded)?;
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
