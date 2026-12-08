use std::sync::{Arc, mpsc};

use nanika_protocol::{
    ExtensionStateFailureKind as Failure, ExtensionStateRequest, ExtensionStateResponse, Message
};

use crate::{ExtensionInstance, ExtensionStateAccess, ExtensionWrite};

pub(crate) struct ExtensionStateOperation {
    pub(crate) request_id: String,
    pub(crate) request: ExtensionStateRequest
}

/// Reader-side admission never waits on disk or on a blocked extension stdin.
pub(crate) struct ExtensionStateDispatcher {
    pub(crate) pending: mpsc::SyncSender<ExtensionStateOperation>,
    pub(crate) input: mpsc::SyncSender<ExtensionWrite>,
    pub(crate) instance: Arc<ExtensionInstance>,
    pub(crate) connected: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) access: Option<ExtensionStateAccess>
}

impl ExtensionStateDispatcher {
    pub(crate) fn dispatch(
        &self,
        request_id: String,
        request: ExtensionStateRequest
    ) -> Result<(), String> {
        if request_id.is_empty()
            || request_id.len() > 128
            || request_id.chars().any(char::is_control)
        {
            return Err("invalid state request ID".into());
        }
        let failure = self._validate(&request).err();
        if let Some(kind) = failure {
            return self._reject(request_id, kind);
        }
        match self.pending.try_send(ExtensionStateOperation {
            request_id,
            request
        }) {
            Ok(()) => Ok(()),
            Err(mpsc::TrySendError::Full(operation)) => {
                self._reject(operation.request_id, Failure::Busy)
            }
            Err(mpsc::TrySendError::Disconnected(operation)) => {
                self._reject(operation.request_id, Failure::StaleInstance)
            }
        }
    }

    fn _validate(&self, request: &ExtensionStateRequest) -> Result<(), Failure> {
        if !self.connected.load(std::sync::atomic::Ordering::Acquire) || !self.instance.is_active()
        {
            return Err(Failure::StaleInstance);
        }
        let access = self.access.as_ref().ok_or(Failure::PermissionDenied)?;
        if let ExtensionStateRequest::Replace {
            expected_revision,
            value
        } = request
        {
            if !access.writable {
                return Err(Failure::PermissionDenied);
            }
            if *expected_revision > 9_007_199_254_740_991 {
                return Err(Failure::InvalidRequest);
            }
            access
                .declaration
                .validate_value(value)
                .map_err(|_| Failure::InvalidValue)?;
        }
        Ok(())
    }

    fn _reject(&self, request_id: String, kind: Failure) -> Result<(), String> {
        let (completion, _) = mpsc::sync_channel(1);
        self.input
            .try_send(ExtensionWrite {
                message: Message::StateResponse {
                    request_id,
                    response: ExtensionStateResponse::Failed { kind }
                },
                completion
            })
            .map_err(|_| "state response transport is unavailable or full".into())
    }
}
