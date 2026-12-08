use std::collections::HashMap;
use std::io;
use std::ptr;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use nanika_protocol::HostServiceResponse;

use crate::{LauncherCommand, process_launch::process_launch};

const COMMAND_EVENT: usize = 1;

pub(crate) struct Notifier(i32);

impl Notifier {
    pub(crate) fn create() -> io::Result<Arc<Self>> {
        let queue = unsafe { libc::kqueue() };
        if queue < 0 {
            return Err(io::Error::last_os_error());
        }
        let event = event(
            COMMAND_EVENT,
            libc::EVFILT_USER,
            libc::EV_ADD | libc::EV_CLEAR,
            0
        );
        if unsafe { libc::kevent(queue, &event, 1, ptr::null_mut(), 0, ptr::null()) } < 0 {
            let error = io::Error::last_os_error();
            unsafe { libc::close(queue) };
            return Err(error);
        }
        Ok(Arc::new(Self(queue)))
    }

    pub(crate) fn wake(&self) -> io::Result<()> {
        let event = event(COMMAND_EVENT, libc::EVFILT_USER, 0, libc::NOTE_TRIGGER);
        if unsafe { libc::kevent(self.0, &event, 1, ptr::null_mut(), 0, ptr::null()) } < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

pub(crate) fn run(receiver: Receiver<LauncherCommand>, notifier: Arc<Notifier>) {
    let queue = notifier.0;
    let mut children = HashMap::<usize, std::process::Child>::new();
    let mut received = event(0, 0, 0, 0);
    'owner: loop {
        let count = unsafe { libc::kevent(queue, ptr::null(), 0, &mut received, 1, ptr::null()) };
        if count < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        let filter = received.filter;
        let identifier = received.ident;
        if filter == libc::EVFILT_USER {
            loop {
                match receiver.try_recv() {
                    Ok(LauncherCommand::Launch {
                        descriptor,
                        response
                    }) => {
                        let result = process_launch(&descriptor)
                            .and_then(|child| match child {
                                Some(child) => register_child(queue, child, &mut children),
                                None => Ok(())
                            })
                            .map(|()| HostServiceResponse::Launched)
                            .map_err(|error| error.to_string());
                        if response.send(result).is_err() {
                            tracing::warn!(
                                "process launch requester closed before receiving the result"
                            );
                        }
                    }
                    Ok(LauncherCommand::Reveal { path, response }) => {
                        let result = super::reveal::reveal(std::path::Path::new(&path))
                            .map(|()| HostServiceResponse::PathRevealed)
                            .map_err(|error| error.to_string());
                        if response.send(result).is_err() {
                            tracing::warn!("reveal requester closed before receiving the result");
                        }
                    }
                    Err(TryRecvError::Disconnected) => {
                        break 'owner;
                    }
                    Err(TryRecvError::Empty) => break
                }
            }
        } else if filter == libc::EVFILT_PROC
            && let Some(mut child) = children.remove(&identifier)
        {
            let _ = child.wait();
        }
    }
    for child in children.into_values() {
        let _ = spawn_reaper(child);
    }
}

fn register_child(
    queue: i32,
    mut child: std::process::Child,
    children: &mut HashMap<usize, std::process::Child>
) -> io::Result<()> {
    let identifier = child.id() as usize;
    let event = event(
        identifier,
        libc::EVFILT_PROC,
        libc::EV_ADD | libc::EV_ONESHOT,
        libc::NOTE_EXIT
    );
    if unsafe { libc::kevent(queue, &event, 1, ptr::null_mut(), 0, ptr::null()) } < 0 {
        if child.try_wait()?.is_none() {
            spawn_reaper(child)?;
        }
        return Ok(());
    }
    children.insert(identifier, child);
    Ok(())
}

fn spawn_reaper(mut child: std::process::Child) -> io::Result<()> {
    std::thread::Builder::new()
        .name("nanika-process-reaper-fallback".to_owned())
        .spawn(move || {
            let _ = child.wait();
        })?;
    Ok(())
}

const fn event(ident: usize, filter: i16, flags: u16, fflags: u32) -> libc::kevent {
    libc::kevent {
        ident,
        filter,
        flags,
        fflags,
        data: 0,
        udata: ptr::null_mut()
    }
}
