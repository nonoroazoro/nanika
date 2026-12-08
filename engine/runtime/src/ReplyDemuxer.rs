use std::sync::{Arc, Mutex};

use nanika_protocol::{FrameError, Message, SourceChunk, SourceRead};

use crate::{ConfigurationProgressHandler, SupervisorError};

pub(crate) type ConfigurationCompletion = Box<dyn FnOnce(Result<(), SupervisorError>) + Send>;
pub(crate) type RefreshCompletion = Box<dyn FnOnce(Result<(), SupervisorError>) + Send>;
pub(crate) type TextReadCompletion = Box<dyn FnOnce(Result<SourceChunk, SupervisorError>) + Send>;

struct _PendingConfiguration {
    id: String,
    progress: ConfigurationProgressHandler,
    completion: ConfigurationCompletion,
    resources: Option<Arc<nanika_localization::ResourceSet>>
}

struct _PendingRefresh {
    id: String,
    generation: u64,
    completion: RefreshCompletion,
    resources: Option<Arc<nanika_localization::ResourceSet>>
}

struct _PendingTextRead {
    id: String,
    generation: u64,
    read: SourceRead,
    completion: TextReadCompletion,
    resources: Option<Arc<nanika_localization::ResourceSet>>
}

#[derive(Default)]
enum _CloseState {
    #[default]
    Open,
    Closed,
    Failed(String)
}

#[derive(Default)]
struct _DemuxState {
    closed: _CloseState,
    configuration: Option<_PendingConfiguration>,
    refresh: Option<_PendingRefresh>,
    text_read: Option<_PendingTextRead>
}

impl _DemuxState {
    fn closed_error(&self) -> Option<SupervisorError> {
        match &self.closed {
            _CloseState::Open => None,
            _CloseState::Closed => Some(SupervisorError::ChannelClosed),
            _CloseState::Failed(message) => {
                Some(SupervisorError::UnexpectedMessage(message.clone()))
            }
        }
    }
}

/// Correlates configuration, refresh, and background text-read replies on the reader thread.
#[derive(Default)]
pub(crate) struct ReplyDemuxer {
    _state: Mutex<_DemuxState>
}

impl ReplyDemuxer {
    pub(crate) fn register_configuration(
        &self,
        id: String,
        progress: ConfigurationProgressHandler,
        resources: Option<Arc<nanika_localization::ResourceSet>>,
        completion: ConfigurationCompletion
    ) -> bool {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(error) = state.closed_error() {
            drop(state);
            completion(Err(error));
            return false;
        }
        if state.configuration.is_some() {
            drop(state);
            completion(Err(SupervisorError::UnexpectedMessage(
                "configuration application is already pending".to_owned()
            )));
            return false;
        }
        state.configuration = Some(_PendingConfiguration {
            id,
            progress,
            completion,
            resources
        });
        true
    }

    pub(crate) fn register_refresh(
        &self,
        id: String,
        generation: u64,
        resources: Option<Arc<nanika_localization::ResourceSet>>,
        completion: RefreshCompletion
    ) -> bool {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(error) = state.closed_error() {
            drop(state);
            completion(Err(error));
            return false;
        }
        if state.refresh.is_some() {
            drop(state);
            completion(Err(SupervisorError::UnexpectedMessage(
                "refresh is already pending".to_owned()
            )));
            return false;
        }
        state.refresh = Some(_PendingRefresh {
            id,
            generation,
            completion,
            resources
        });
        true
    }

    pub(crate) fn register_text_read(
        &self,
        id: String,
        generation: u64,
        read: impl Into<SourceRead>,
        resources: Option<Arc<nanika_localization::ResourceSet>>,
        completion: TextReadCompletion
    ) -> bool {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(error) = state.closed_error() {
            drop(state);
            completion(Err(error));
            return false;
        }
        let previous = state.text_read.replace(_PendingTextRead {
            id,
            generation,
            read: read.into(),
            completion,
            resources
        });
        drop(state);
        if let Some(previous) = previous {
            (previous.completion)(Err(SupervisorError::Cancelled("superseded text read")));
        }
        true
    }

    pub(crate) fn fail_configuration(&self, error: SupervisorError) {
        let configuration = self
            ._state
            .lock()
            .unwrap_or_else(|state| state.into_inner())
            .configuration
            .take();
        if let Some(pending) = configuration {
            (pending.completion)(Err(error));
        }
    }

    pub(crate) fn fail_refresh(&self, error: SupervisorError) {
        let refresh = self
            ._state
            .lock()
            .unwrap_or_else(|state| state.into_inner())
            .refresh
            .take();
        if let Some(pending) = refresh {
            (pending.completion)(Err(error));
        }
    }

    pub(crate) fn fail_text_read(&self, error: SupervisorError) {
        let text_read = self
            ._state
            .lock()
            .unwrap_or_else(|state| state.into_inner())
            .text_read
            .take();
        if let Some(pending) = text_read {
            (pending.completion)(Err(error));
        }
    }

    pub(crate) fn fail_overflow(&self, message: String) {
        let (configuration, refresh, text_read) =
            self._take_all_with(_CloseState::Failed(message.clone()));
        if let Some(pending) = configuration {
            (pending.completion)(Err(SupervisorError::UnexpectedMessage(message.clone())));
        }
        if let Some(pending) = refresh {
            (pending.completion)(Err(SupervisorError::UnexpectedMessage(message.clone())));
        }
        if let Some(pending) = text_read {
            (pending.completion)(Err(SupervisorError::UnexpectedMessage(message)));
        }
    }

    pub(crate) fn fail_closed(&self) {
        let (configuration, refresh, text_read) = self._take_all_closed();
        if let Some(pending) = configuration {
            (pending.completion)(Err(SupervisorError::ChannelClosed));
        }
        if let Some(pending) = refresh {
            (pending.completion)(Err(SupervisorError::ChannelClosed));
        }
        if let Some(pending) = text_read {
            (pending.completion)(Err(SupervisorError::ChannelClosed));
        }
    }

    pub(crate) fn dispatch(&self, frame: &Result<Option<Message>, FrameError>) -> bool {
        let Ok(Some(message)) = frame else {
            let (configuration, refresh, text_read) = self._take_all_closed();
            let make_error = |label: &str| match frame {
                Ok(None) | Ok(Some(_)) => SupervisorError::ChannelClosed,
                Err(error) => {
                    SupervisorError::UnexpectedMessage(format!("{label} transport failed: {error}"))
                }
            };
            if let Some(pending) = configuration {
                (pending.completion)(Err(make_error("configuration")));
            }
            if let Some(pending) = refresh {
                (pending.completion)(Err(make_error("refresh")));
            }
            if let Some(pending) = text_read {
                (pending.completion)(Err(make_error("Text read")));
            }
            return false;
        };

        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match message {
            Message::ConfigurationProgress {
                request_id,
                progress
            } => {
                let Some(current) = state.configuration.as_ref() else {
                    return true;
                };
                if current.id != *request_id {
                    return true;
                }
                // Reject invalid progress but retain the accepted task until terminal acknowledgement.
                if let Err(error) = nanika_localization::validate_progress_presentation(
                    progress,
                    current.resources.as_deref()
                ) {
                    tracing::warn!(request_id, %error, "invalid configuration progress");
                    return true;
                }
                let handler = Arc::clone(&current.progress);
                drop(state);
                handler(progress.clone());
                true
            }
            Message::ConfigurationApplied { request_id } => {
                if state
                    .configuration
                    .as_ref()
                    .is_some_and(|pending| pending.id == *request_id)
                {
                    let pending = state
                        .configuration
                        .take()
                        .expect("pending configuration reply");
                    drop(state);
                    (pending.completion)(Ok(()));
                    return true;
                }
                false
            }
            Message::Refreshed {
                request_id,
                generation
            } => {
                if state.refresh.as_ref().is_some_and(|pending| {
                    pending.id == *request_id && pending.generation == *generation
                }) {
                    let pending = state.refresh.take().expect("pending refresh reply");
                    drop(state);
                    (pending.completion)(Ok(()));
                    return true;
                }
                false
            }
            Message::TextReadResult {
                request_id,
                generation: actual,
                chunk
            } => {
                if state
                    .text_read
                    .as_ref()
                    .is_some_and(|pending| pending.id == *request_id)
                {
                    let pending = state.text_read.take().expect("pending text read");
                    drop(state);
                    let result = if pending.generation != *actual {
                        Err(SupervisorError::UnexpectedMessage(
                            "Text read generation does not match.".to_owned()
                        ))
                    } else {
                        chunk
                            .validate_for(&pending.read)
                            .and_then(|()| {
                                nanika_localization::validate_source_presentation(
                                    chunk,
                                    pending.resources.as_deref()
                                )
                            })
                            .map(|()| chunk.clone())
                            .map_err(SupervisorError::UnexpectedMessage)
                    };
                    (pending.completion)(result);
                }
                // Stale text-read replies never leak into the main foreground receiver.
                true
            }
            Message::Error {
                request_id: None,
                error
            } => {
                let configuration = state.configuration.take();
                let refresh = state.refresh.take();
                let text_read = state.text_read.take();
                drop(state);
                if let Some(pending) = configuration {
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                }
                if let Some(pending) = refresh {
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                }
                if let Some(pending) = text_read {
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                }
                false
            }
            Message::Error {
                request_id: Some(request_id),
                error
            } => {
                if state
                    .configuration
                    .as_ref()
                    .is_some_and(|pending| pending.id == *request_id)
                {
                    let pending = state.configuration.take().expect("pending configuration");
                    drop(state);
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                    return true;
                }
                if state
                    .refresh
                    .as_ref()
                    .is_some_and(|pending| pending.id == *request_id)
                {
                    let pending = state.refresh.take().expect("pending refresh");
                    drop(state);
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                    return true;
                }
                if state
                    .text_read
                    .as_ref()
                    .is_some_and(|pending| pending.id == *request_id)
                {
                    let pending = state.text_read.take().expect("pending text read");
                    drop(state);
                    let prepared =
                        crate::prepare_extension_error(error.clone(), pending.resources.as_deref());
                    (pending.completion)(Err(prepared));
                    return true;
                }
                request_id.starts_with("text-read-")
            }
            _ => false
        }
    }

    fn _take_all_closed(
        &self
    ) -> (
        Option<_PendingConfiguration>,
        Option<_PendingRefresh>,
        Option<_PendingTextRead>
    ) {
        self._take_all_with(_CloseState::Closed)
    }

    fn _take_all_with(
        &self,
        next: _CloseState
    ) -> (
        Option<_PendingConfiguration>,
        Option<_PendingRefresh>,
        Option<_PendingTextRead>
    ) {
        let mut state = self
            ._state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if matches!(state.closed, _CloseState::Open) || matches!(next, _CloseState::Failed(_)) {
            state.closed = next;
        }
        (
            state.configuration.take(),
            state.refresh.take(),
            state.text_read.take()
        )
    }
}

#[cfg(test)]
#[path = "../tests/ReplyDemuxer.rs"]
mod tests;
