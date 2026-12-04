use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

use nanika_protocol::{
    ExtensionStateFailureKind as Failure, ExtensionStateRequest,
    ExtensionStateResponse as Response, Message
};
use nanika_storage::{ExtensionStateError, ExtensionStateStore};

use crate::{
    ExtensionInstance, ExtensionStateAccess, ExtensionStateDispatcher, ExtensionStateOperation,
    ExtensionWrite
};

/// One bounded state lane per live extension. Closing admission drains admitted
/// writes; retirement rejects queued work before its storage admission point.
pub(crate) struct ExtensionStateWorker {
    _thread: JoinHandle<()>
}

impl ExtensionStateWorker {
    pub(crate) fn spawn(
        extension_id: String,
        instance: Arc<ExtensionInstance>,
        access: Option<ExtensionStateAccess>,
        input: mpsc::SyncSender<ExtensionWrite>
    ) -> std::io::Result<(Self, ExtensionStateDispatcher)> {
        let (pending, operations) = mpsc::sync_channel::<ExtensionStateOperation>(8);
        let connected = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let dispatcher = ExtensionStateDispatcher {
            connected: connected.clone(),
            pending,
            input: input.clone(),
            instance: instance.clone(),
            access: access.clone()
        };
        let thread = std::thread::Builder::new()
            .name("nanika-extension-state".into())
            .spawn(move || {
                let mut store = None;
                while let Ok(operation) = operations.recv() {
                    let response = Self::_execute(
                        &extension_id,
                        &instance,
                        &connected,
                        access.as_ref(),
                        &mut store,
                        operation.request
                    );
                    let (completion, _) = mpsc::sync_channel(1);
                    // Accepted storage work settles even if its reply can no longer
                    // be observed. Never block shutdown on a stalled child stdin pipe.
                    let mut write = Some(ExtensionWrite {
                        message: Message::StateResponse {
                            request_id: operation.request_id,
                            response
                        },
                        completion
                    });
                    loop {
                        match input.try_send(write.take().unwrap()) {
                            Ok(()) | Err(mpsc::TrySendError::Disconnected(_)) => break,
                            Err(mpsc::TrySendError::Full(pending_write)) => {
                                if !connected.load(std::sync::atomic::Ordering::Acquire) {
                                    break;
                                }
                                write = Some(pending_write);
                                std::thread::sleep(std::time::Duration::from_millis(2));
                            }
                        }
                    }
                }
            })?;
        Ok((Self { _thread: thread }, dispatcher))
    }

    pub(crate) fn join(self) -> std::io::Result<()> {
        self._thread
            .join()
            .map_err(|_| std::io::Error::other("extension state worker panicked"))
    }

    fn _execute(
        extension_id: &str,
        instance: &ExtensionInstance,
        connected: &std::sync::atomic::AtomicBool,
        access: Option<&ExtensionStateAccess>,
        store: &mut Option<ExtensionStateStore>,
        request: ExtensionStateRequest
    ) -> Response {
        // Retirement after this admission preserves the accepted transaction.
        if !connected.load(std::sync::atomic::Ordering::Acquire)
            || instance.with_active(|| ()).is_none()
        {
            return Response::Failed {
                kind: Failure::StaleInstance
            };
        }
        let Some(access) = access else {
            return Response::Failed {
                kind: Failure::PermissionDenied
            };
        };
        let result = (|| {
            if store.is_none() {
                *store = Some(ExtensionStateStore::open(
                    &access.database,
                    extension_id,
                    access.declaration.max_bytes
                )?);
            }
            let store = store.as_mut().expect("state store opened");
            match request {
                ExtensionStateRequest::Read {} => Self::_read(store, access),
                ExtensionStateRequest::Replace {
                    expected_revision,
                    value
                } => {
                    let state = store.replace(
                        expected_revision,
                        access.declaration.schema_version,
                        &value
                    )?;
                    Ok(Response::Replaced {
                        revision: state.revision
                    })
                }
            }
        })();
        match result {
            Ok(response) => response,
            Err(ExtensionStateError::Conflict { current_revision }) => {
                Response::Conflict { current_revision }
            }
            Err(error) => Response::Failed {
                kind: match error {
                    ExtensionStateError::InvalidDocument => Failure::InvalidValue,
                    ExtensionStateError::RevisionExhausted => Failure::RevisionExhausted,
                    _ => Failure::Storage
                }
            }
        }
    }

    /// Absence uses the current format; persisted documents retain their migration source version.
    fn _read(
        store: &ExtensionStateStore,
        access: &ExtensionStateAccess
    ) -> Result<Response, ExtensionStateError> {
        let mut state = store.read()?;
        if state.revision == 0 {
            state.schema_version = access.declaration.schema_version;
        }
        access
            .declaration
            .validate_read(state.schema_version, &state.value)
            .map_err(|_| ExtensionStateError::InvalidDocument)?;
        Ok(Response::Read {
            schema_version: state.schema_version,
            revision: state.revision,
            value: state.value
        })
    }
}

#[cfg(test)]
#[path = "../tests/ExtensionStateWorker.rs"]
mod tests;
