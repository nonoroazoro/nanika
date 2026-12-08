//! Shared Rust SDK for built-in and external Nanika extensions.
//!
//! Provides a managed extension runtime loop, protocol handshake and shutdown discipline,
//! correlated host-service requests, optimistic host state persistence, list view helpers,
//! and catalog publishing primitives.

#![forbid(unsafe_code)]

#[path = "CatalogChannel.rs"]
mod catalog_channel;
pub mod host_service;
pub mod list_view;
pub mod runtime;
#[path = "RuntimePaths.rs"]
mod runtime_paths;
pub mod state;

pub use catalog_channel::CatalogChannel;
pub use host_service::{HostServiceClient, HostServiceMatch, HostServiceResolution};
pub use list_view::{ListViewHelper, ListWindow};
pub use runtime::{
    EventReceiver, EventSender, ExtensionContext, ExtensionError, ExtensionHandler,
    ExtensionRuntime, ProtocolSender, event_channel
};
pub use runtime_paths::RuntimePaths;
pub use state::{StateChange, StateClient, StateDocument, StateError, StateReconcile};
