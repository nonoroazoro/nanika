use std::ffi::OsString;
use std::path::PathBuf;

use nanika_extension_chat::Provider;
use nanika_extension_chat::session::{SessionCommand, SessionEvent};
use nanika_extension_sdk::EventSender;

use crate::chat_event::ChatEvent;
use crate::chat_process::ChatProcess;
use crate::history_requests::HistoryRequests;
use crate::session_worker::{SendCommandError, SessionWorker};

/// Dedicated runtime owner for read-only provider history requests.
#[derive(Default)]
pub(crate) struct HistoryRuntime {
    pub(crate) requests: HistoryRequests,
    _worker: Option<SessionWorker>,
    _target: Option<(Provider, PathBuf, OsString, Option<String>)>,
    _closing: bool
}

impl HistoryRuntime {
    pub(crate) fn enqueue(&mut self, owner: u64, command: SessionCommand) {
        self.requests.push(owner, command);
    }

    pub(crate) fn transfer_owner(&mut self, previous: u64, current: u64) {
        self.requests.transfer(previous, current);
    }

    pub(crate) fn close_worker(&mut self) {
        if let Some(worker) = self._worker.as_mut() {
            worker.close();
            self._closing = true;
        } else {
            self._target = None;
        }
    }

    pub(crate) fn dispatch_pending(
        &mut self,
        sender: &EventSender<ChatEvent>,
        process: &mut ChatProcess
    ) {
        while let Some(owner) = self.requests.peek_next_owner() {
            let Some((provider, executable, proxy, discovery_pending)) =
                process.history_target_for(owner)
            else {
                self.requests.discard_next();
                continue;
            };
            let Some(executable) = executable else {
                if !discovery_pending {
                    if let Some(worker) = self._worker.as_mut()
                        && !self._closing
                    {
                        worker.close();
                        self._closing = true;
                    }
                    self.requests.next();
                    if let Some((owner, event)) = self
                        .requests
                        .failed(std::io::Error::other("Provider connection is unavailable."))
                    {
                        process.on_session_event(owner, event);
                    }
                    continue;
                }
                break;
            };

            let desired = (
                provider,
                executable.candidate.launch_path.clone(),
                executable.search_path.clone(),
                proxy.clone()
            );
            if self._worker.is_some() {
                if !self._closing && self._target.as_ref() != Some(&desired) {
                    if let Some(worker) = self._worker.as_mut() {
                        worker.close();
                    }
                    self._closing = true;
                }
                if self._closing {
                    break;
                }
            } else if !self._closing {
                match SessionWorker::start_history(provider, executable, proxy, sender.clone()) {
                    Ok(worker) => {
                        self._worker = Some(worker);
                        self._target = Some(desired);
                    }
                    Err(error) => {
                        self.requests.next();
                        if let Some((owner, event)) = self.requests.failed(error) {
                            process.on_session_event(owner, event);
                        }
                        continue;
                    }
                }
            } else {
                break;
            }

            if !self._closing
                && let Some(worker) = self._worker.as_mut()
                && let Some(command) = self.requests.next()
            {
                match worker.send(command) {
                    Ok(()) => break,
                    Err(SendCommandError::Full(command)) => {
                        self.requests.requeue(command);
                        break;
                    }
                    Err(SendCommandError::Disconnected(_, error)) => {
                        worker.close();
                        self._closing = true;
                        if let Some((owner, event)) =
                            self.requests.failed(std::io::Error::other(error))
                        {
                            process.on_session_event(owner, event);
                        }
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    pub(crate) fn handle_event(&mut self, event: SessionEvent, process: &mut ChatProcess) {
        if matches!(event, SessionEvent::History(_))
            && let Some(owner) = self.requests.active.take()
        {
            process.on_session_event(owner, event);
        }
    }

    pub(crate) fn handle_closed(&mut self, error: Option<String>, process: &mut ChatProcess) {
        self._worker = None;
        self._closing = false;
        self._target = None;
        if let Some((owner, event)) = self.requests.failed(std::io::Error::other(
            error.unwrap_or_else(|| "History connection closed.".into())
        )) {
            process.on_session_event(owner, event);
        }
    }
}
