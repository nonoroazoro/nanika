use serde::{Deserialize, Serialize};

use crate::{
    Candidate, ExtensionConfiguration, HostServiceRequest, HostServiceResponse, NavigationEffect,
    View, ViewEvent
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Message {
    Initialize {
        request_id: String,
        protocol: String,
        configuration: ExtensionConfiguration
    },
    Initialized {
        request_id: String,
        protocol: String
    },
    /// Invalidate the catalog or current query according to the declared Root Search mode.
    CandidatesChanged,
    CatalogRead {
        request_id: String
    },
    CatalogBatch {
        request_id: String,
        batch: crate::CatalogBatch
    },
    CatalogApplied {
        transaction: u64
    },
    /// Extension-owned view data changed. The host refreshes the visible route of this instance.
    ViewsChanged {
        text: crate::TextInvalidation
    },
    /// Instance-scoped accepted work, independent of open views. Publish true before
    /// acknowledging work that outlives a response, and false only after it settles.
    BackgroundWorkChanged {
        active: bool
    },
    /// Best-effort hint for entries that are about to be visible in the host UI.
    PrepareEntries {
        generation: u64,
        entry_ids: Vec<String>
    },
    Query {
        request_id: String,
        generation: u64,
        query: String,
        /// Permit a patch against the last completed snapshot for this generation.
        incremental: bool
    },
    Snapshot {
        request_id: String,
        generation: u64,
        complete: bool,
        replace: bool,
        removed: Vec<String>,
        entries: Vec<Candidate>
    },
    Invoke {
        request_id: String,
        generation: u64,
        entry_id: String,
        action_id: String
    },
    Result {
        request_id: String,
        generation: u64,
        effect: NavigationEffect
    },
    ViewEvent {
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        event: ViewEvent
    },
    ViewUpdated {
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        effect: NavigationEffect,
        view: Option<View>
    },
    ViewClose {
        request_id: String,
        view_id: String
    },
    /// Read immutable source independently of view events and their revisions.
    TextRead {
        request_id: String,
        generation: u64,
        view_id: String,
        read: crate::SourceRead
    },
    TextReadResult {
        request_id: String,
        generation: u64,
        chunk: crate::SourceChunk
    },
    ViewClosed {
        request_id: String,
        view_id: String
    },
    Cancel {
        request_id: String,
        generation: u64
    },
    Refresh {
        request_id: String,
        generation: u64
    },
    Refreshed {
        request_id: String,
        generation: u64
    },
    ConfigurationChanged {
        request_id: String,
        configuration: ExtensionConfiguration
    },
    ConfigurationProgress {
        request_id: String,
        progress: crate::OperationProgress
    },
    ConfigurationApplied {
        request_id: String
    },
    HostRequest {
        request_id: String,
        parent_request_id: String,
        generation: u64,
        request: HostServiceRequest
    },
    HostResponse {
        request_id: String,
        parent_request_id: String,
        generation: u64,
        response: HostServiceResponse
    },
    /// Authority is the authenticated connection, independent of any open view.
    StateRequest {
        request_id: String,
        request: crate::ExtensionStateRequest
    },
    StateResponse {
        request_id: String,
        response: crate::ExtensionStateResponse
    },
    Error {
        request_id: Option<String>,
        error: crate::ProtocolError
    }
}

impl Message {
    /// Returns the correlation request ID for messages that participate in a request/response pair.
    pub fn request_id(&self) -> Option<&str> {
        match self {
            Self::Initialize { request_id, .. }
            | Self::Initialized { request_id, .. }
            | Self::CatalogRead { request_id }
            | Self::CatalogBatch { request_id, .. }
            | Self::Query { request_id, .. }
            | Self::Snapshot { request_id, .. }
            | Self::Invoke { request_id, .. }
            | Self::Result { request_id, .. }
            | Self::ViewEvent { request_id, .. }
            | Self::ViewUpdated { request_id, .. }
            | Self::ViewClose { request_id, .. }
            | Self::ViewClosed { request_id, .. }
            | Self::TextRead { request_id, .. }
            | Self::TextReadResult { request_id, .. }
            | Self::Cancel { request_id, .. }
            | Self::Refresh { request_id, .. }
            | Self::Refreshed { request_id, .. }
            | Self::ConfigurationChanged { request_id, .. }
            | Self::ConfigurationProgress { request_id, .. }
            | Self::ConfigurationApplied { request_id }
            | Self::HostRequest { request_id, .. }
            | Self::HostResponse { request_id, .. }
            | Self::StateRequest { request_id, .. }
            | Self::StateResponse { request_id, .. } => Some(request_id.as_str()),
            Self::Error { request_id, .. } => request_id.as_deref(),
            Self::CatalogApplied { .. }
            | Self::CandidatesChanged
            | Self::ViewsChanged { .. }
            | Self::BackgroundWorkChanged { .. }
            | Self::PrepareEntries { .. } => None
        }
    }
}
