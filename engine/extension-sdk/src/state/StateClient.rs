use nanika_protocol::{
    ExtensionStateRequest as Request, ExtensionStateResponse as Response, Message
};

use crate::{StateChange, StateDocument, StateError, StateReconcile};

const MAX_STATE_REVISION: u64 = 9_007_199_254_740_991;

/// Generalized optimistic CAS state client supporting coalesced updates and bounded conflict retry.
pub struct StateClient<D: StateDocument> {
    document: Option<D>,
    _desired: Option<D::Patch>,
    _queued: Option<D::Patch>,
    _revision: u64,
    _sequence: u64,
    _pending: Option<(String, bool)>,
    _request: Option<Message>,
    _conflicts: u8,
    _prefix: String
}

impl<D: StateDocument> Default for StateClient<D> {
    fn default() -> Self {
        Self::new("state")
    }
}

impl<D: StateDocument> StateClient<D> {
    /// Creates a new state client using `prefix` for generated request IDs.
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            document: None,
            _desired: None,
            _queued: None,
            _revision: 0,
            _sequence: 0,
            _pending: None,
            _request: None,
            _conflicts: 0,
            _prefix: prefix.into()
        }
    }

    /// Returns true once the initial state document has been loaded from the host.
    pub fn loaded(&self) -> bool {
        self.document.is_some()
    }

    /// Returns a reference to the latest loaded and acknowledged document, if available.
    pub fn document(&self) -> Option<&D> {
        self.document.as_ref()
    }

    /// Returns true when a write intent has not yet been acknowledged or reconciled.
    pub fn has_unreconciled_write(&self) -> bool {
        self._desired.is_some()
    }

    /// Returns true while a read or replace request is awaiting a host reply.
    pub fn pending(&self) -> bool {
        self._pending.is_some()
    }

    /// Returns true when a follow-up patch is queued behind an in-flight request.
    pub fn has_queued(&self) -> bool {
        self._queued.is_some()
    }

    /// Queues an initial or explicit state read request.
    pub fn read(&mut self) -> Result<(), &'static str> {
        if self._pending.is_some() {
            return Err("State request is already pending.");
        }
        self._queue(Request::Read {});
        Ok(())
    }

    /// Applies or coalesces a state patch. Coalesces behind any active read or replace request.
    pub fn update(&mut self, patch: D::Patch) -> Result<(), &'static str> {
        if self._pending.is_some() {
            match &mut self._queued {
                Some(existing) => D::merge_patches(existing, patch),
                None => self._queued = Some(patch)
            }
            return Ok(());
        }
        if self.document.is_none() || self._desired.is_some() {
            return Err("State is not ready for another update.");
        }
        self._desired = Some(patch);
        self._conflicts = 0;
        self._replace();
        Ok(())
    }

    /// Reconciles an uncertain acknowledgement by reading remote state before retrying writes.
    pub fn retry(&mut self) -> Result<(), &'static str> {
        if self._pending.is_some() {
            return Err("State request is already pending.");
        }
        self._conflicts = 0;
        self.read()
    }

    /// Expires the currently pending request, returning true if one was active.
    pub fn expire(&mut self) -> bool {
        self._request = None;
        self._pending.take().is_some()
    }

    /// Takes the next outbound `Message::StateRequest` frame produced by this client.
    pub fn take_request(&mut self) -> Option<Message> {
        self._request.take()
    }

    /// Processes an incoming `Message::StateResponse` for the currently pending request.
    pub fn receive(
        &mut self,
        request_id: &str,
        response: Response
    ) -> Option<Result<StateChange, StateError>> {
        let (expected, reading) = self._pending.as_ref()?;
        if expected != request_id {
            return None;
        }
        let reading = *reading;
        self._pending = None;
        let result = match response {
            Response::Read {
                revision,
                value,
                schema_version
            } if reading => {
                if !D::supports_schema_version(schema_version) {
                    return Some(Err(StateError::UnsupportedSchemaVersion));
                }
                if revision > MAX_STATE_REVISION {
                    return Some(Err(StateError::InvalidRevision));
                }
                let remote = match D::decode(schema_version, value) {
                    Ok(decoded) => decoded,
                    Err(error) => return Some(Err(StateError::Decode(error)))
                };
                let pending_action = match (&self.document, &self._desired) {
                    (Some(previous), Some(desired)) => match previous.reconcile(&remote, desired) {
                        Ok(action) => Some(action),
                        Err(error) => {
                            self._revision = revision;
                            self.document = Some(remote);
                            return Some(Err(StateError::Reconcile(error)));
                        }
                    },
                    _ => None
                };
                self._revision = revision;
                self.document = Some(remote);
                match (self._desired.take(), pending_action) {
                    (None, _) => Some(Ok(StateChange::Loaded)),
                    (Some(_), Some(StateReconcile::AlreadyApplied)) => Some(Ok(StateChange::Saved)),
                    (Some(desired), _) => {
                        self._desired = Some(desired);
                        self._replace();
                        None
                    }
                }
            }
            Response::Replaced { revision }
                if !reading && revision <= MAX_STATE_REVISION && revision == self._revision + 1 =>
            {
                self._revision = revision;
                if let (Some(document), Some(patch)) = (&mut self.document, self._desired.take()) {
                    document.apply_patch(patch);
                }
                Some(Ok(StateChange::Saved))
            }
            Response::Conflict { .. } if !reading && self._conflicts == 0 => {
                self._conflicts += 1;
                self._queue(Request::Read {});
                None
            }
            Response::Conflict { .. } => Some(Err(StateError::ConcurrentConflict)),
            Response::Failed { .. } => Some(Err(StateError::HostOperationFailed)),
            _ => Some(Err(StateError::InvalidAcknowledgement))
        };
        if result.as_ref().is_some_and(Result::is_ok) {
            self._flush_queued();
        }
        result
    }

    fn _flush_queued(&mut self) {
        if let Some(patch) = self._queued.take() {
            self._desired = Some(patch);
            self._conflicts = 0;
            self._replace();
        }
    }

    fn _replace(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        let value = document.encode(self._desired.as_ref());
        self._queue(Request::Replace {
            expected_revision: self._revision,
            value
        });
    }

    fn _queue(&mut self, request: Request) {
        self._sequence = self._sequence.wrapping_add(1);
        let id = format!("{}-{}", self._prefix, self._sequence);
        self._pending = Some((id.clone(), matches!(request, Request::Read {})));
        self._request = Some(Message::StateRequest {
            request_id: id,
            request
        });
    }
}
