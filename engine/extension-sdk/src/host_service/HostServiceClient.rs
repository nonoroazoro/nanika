use std::collections::HashMap;

use nanika_protocol::{FrameError, HostServiceRequest, HostServiceResponse, Message};

use crate::{HostServiceMatch, HostServiceResolution, ProtocolSender};

struct _PendingHostRequest<T> {
    parent_request_id: String,
    generation: u64,
    context: T
}

/// Non-blocking tracker that correlates outgoing `HostRequest` frames with `HostResponse`.
pub struct HostServiceClient<T = ()> {
    _next_sequence: u64,
    _pending: HashMap<String, _PendingHostRequest<T>>
}

impl<T> Default for HostServiceClient<T> {
    fn default() -> Self {
        Self {
            _next_sequence: 0,
            _pending: HashMap::new()
        }
    }
}

impl<T> HostServiceClient<T> {
    /// Creates an empty host service client.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sends a correlated `Message::HostRequest` without blocking the runtime loop.
    pub fn request(
        &mut self,
        sender: &ProtocolSender,
        parent_request_id: impl Into<String>,
        generation: u64,
        request: HostServiceRequest,
        context: T
    ) -> Result<String, FrameError> {
        let parent_request_id = parent_request_id.into();
        let next_sequence = self._next_sequence.wrapping_add(1);
        let request_id = format!("host-{next_sequence}-{parent_request_id}");
        sender.send(&Message::HostRequest {
            request_id: request_id.clone(),
            parent_request_id: parent_request_id.clone(),
            generation,
            request
        })?;
        self._next_sequence = next_sequence;
        self._pending.insert(
            request_id.clone(),
            _PendingHostRequest {
                parent_request_id,
                generation,
                context
            }
        );
        Ok(request_id)
    }

    /// Matches an incoming `HostResponse` against pending requests.
    ///
    /// On authority mismatch (`parent_request_id` or `generation` differs), the pending entry
    /// remains tracked so stale or spoofed responses cannot settle accepted work. Call
    /// [`Self::remove`] if the extension wants to abort and discard the pending entry instead.
    pub fn resolve(
        &mut self,
        request_id: &str,
        parent_request_id: &str,
        generation: u64,
        response: HostServiceResponse
    ) -> HostServiceResolution<T> {
        let Some(pending) = self._pending.get(request_id) else {
            return HostServiceResolution::Unknown;
        };
        if pending.parent_request_id != parent_request_id || pending.generation != generation {
            return HostServiceResolution::Mismatched;
        }
        let pending = self
            ._pending
            .remove(request_id)
            .expect("pending host request existed");
        HostServiceResolution::Matched(HostServiceMatch {
            parent_request_id: pending.parent_request_id,
            generation: pending.generation,
            response,
            context: pending.context
        })
    }

    /// Removes and returns a tracked host request by its service `request_id`.
    pub fn remove(&mut self, request_id: &str) -> Option<(String, u64, T)> {
        self._pending.remove(request_id).map(|pending| {
            (
                pending.parent_request_id,
                pending.generation,
                pending.context
            )
        })
    }

    /// Returns true while at least one host service request awaits a response.
    pub fn has_pending(&self) -> bool {
        !self._pending.is_empty()
    }

    /// Drains all pending host request contexts, typically during shutdown cleanup.
    pub fn drain(&mut self) -> impl Iterator<Item = T> + '_ {
        self._pending.drain().map(|(_, pending)| pending.context)
    }
}
