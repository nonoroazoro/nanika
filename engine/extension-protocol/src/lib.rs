//! Nanika's shared extension wire protocol and bounded declarative UI.
//!
//! Built-in and external extensions use the same messages and validation rules. The host
//! inventory determines built-in identity; a wire message cannot request that status.
//! Provider APIs and domain execution belong inside an extension, not in this protocol.
//!
//! # Implementing an extension
//!
//! 1. Declare the executable, root-search contribution, permissions, configuration and optional
//!    state in the ordinary extension manifest. Manifest parsing lives in
//!    `engine/extension-management`; this crate defines the runtime wire contract.
//! 2. Read [`Message::Initialize`] before serving requests. Verify [`PROTOCOL_NAME`] and reply
//!    with [`Message::Initialized`] using the same request ID and protocol name.
//! 3. Implement the messages needed by the declared capabilities. Echo request IDs, generations
//!    and view IDs where the response defines them; do not substitute the newest request's identity.
//! 4. Publish a [`View`] through [`NavigationEffect::Push`] when opening a view. Use the shared
//!    list, detail or conversation presentation rather than extension-supplied executable UI.
//! 5. Handle cancellation and connection closure without replaying uncertain side effects.
//!
//! `apps/extensions/examples/localized` is a small read-only external example. The larger
//! `apps/extensions/fixtures/protocol` exercises protocol behavior for repository verification;
//! it is not a third-party interoperability certification.
//!
//! # Transport
//!
//! Each frame is a four-byte little-endian unsigned payload length followed by that many bytes
//! of UTF-8 JSON representing [`Message`]. This is not newline-delimited JSON. Keep stdout for
//! frames and send diagnostics to stderr. [`read_frame`] distinguishes clean EOF from a partial
//! frame; [`write_frame`] checks [`MAX_EXTENSION_MESSAGE_BYTES`] before publishing bytes.
//! Independent implementations must enforce the same frame bound before allocating a payload.
//!
//! # Extension storage ownership
//!
//! The host supplies `--data-root` and `--cache-root` scoped to the current extension identity,
//! never the global Nanika roots. `TMPDIR`, `TMP` and `TEMP` point to that extension's cache/tmp.
//! Configuration is host-managed in `<config_root>/extensions/<id>.jsonc`; the ordinary
//! state service uses one independent `extensions/<id>/state.db` per extension under the data root.
//! Domain databases and payloads belong below the supplied data root; icon caches below
//! `cache-root/icons`. No state, configuration or temporary-directory migration is implicit.
//! These namespaces isolate host-managed data, not arbitrary OS filesystem access by executables.
//!
//! # Publications, navigation and text
//!
//! View revisions must be positive JSON-safe integers, at most 2^53 - 1, so identity survives
//! the host frontend bridge exactly. [`validate_view_revision`] applies to both pushed and
//! updated publications. In [`Message::ViewUpdated`], a replacement view
//! must advance that revision; without a replacement, the revision must remain unchanged.
//! A host-generated [`ViewEvent::Invalidated`] refresh does not initiate navigation. Return
//! [`NavigationEffect::None`] for that refresh. User actions can push, pop or dismiss views.
//!
//! [`Message::ViewsChanged`] carries [`TextInvalidation`]: an empty document list changes only
//! presentation, an explicit list revokes those documents, and `None` revokes all documents.
//! Republish revoked documents before serving them through their renewed authority. Text reads
//! identify immutable [`TextDocument`] revisions independently of view revisions. Do not mutate
//! an existing source revision while a host may still read it.
//!
//! Cursor-backed lists set [`ListView::has_more`] while another native page can be requested.
//! Section totals then describe the known prefix. The host requests a range near its end;
//! the extension may acknowledge existing coverage and append asynchronously. Appends preserve
//! collection identity, existing item IDs and positions. Search/reordering creates a new identity.
//! Clear has_more while fetching or after exhaustion. Deliver bounded windows even when the
//! known prefix is larger; selection remains independently published.
//!
//! [`ViewEvent::validate_response`] defines required collection identity and range coverage.
//! [`View::validate`] bounds publications and validates controls. Localized references undergo
//! additional host localization validation; successful serialization alone is not admission.
//!
//! # Conversation input and accepted work
//!
//! [`ConversationView::binding`] identifies an input session. Its collection ID changes when
//! message IDs or order change, not for each streamed text append. Within a binding, submission
//! IDs increase monotonically and must not be replayed after a failed or lost response.
//! [`ConversationEvent::validate_response`] requires text and option submissions to acknowledge
//! the exact submission through [`ConversationOperation`], beyond its pending state, before
//! the host may consider admission settled. Permission responses must consume the published
//! request; changed consent requires the user to review the current publication.
//!
//! Publish [`Message::BackgroundWorkChanged`] with `active: true` before acknowledging accepted
//! work that outlives its response, and `false` only when it settles. View visibility and view
//! lifetime do not own that work. The host owns application lifecycle decisions.
//!
//! # Host services and state
//!
//! [`Message::HostRequest`] is scoped to its active parent request and generation. Permissions
//! come from the registered manifest and identity from the connection, not caller-provided
//! claims. Preparation is distinct from side-effect admission; cancellation cannot retract an
//! already admitted effect or justify retrying an unconfirmed one.
//!
//! [`ExtensionStateRequest`] uses instance-scoped authority independently of open views. Writes
//! require declared writable state, schema-valid bounded values and the expected stored revision.
//! A conflict requires reconciliation, not an unconditional overwrite. Configuration application
//! and persistence follow the manifest's declared policy rather than an extension-local duplicate
//! configuration store.
//!
//! # Inline configuration prerequisites
//!
//! A [`ConversationView`] may publish [`ViewSetup`] while retaining existing messages. Setup
//! describes a prerequisite; it does not grant permission to execute old session operations.
//! Publish the appropriate disabled actions and reason until the prerequisite is satisfied.
//! Its primary action must be an enabled ordinary action, distinct from the composer and rename
//! submission actions. Text-input actions require [`ConversationEvent::TextSubmitted`].
//!
//! [`ViewConfigurationControl`] references a manifest-declared configuration key, not a host
//! storage path. The host's inline directory picker requires a directory-list schema limited
//! to one item. It validates current session, route, instance and the published key before
//! opening the picker and again before committing its result. Removing the control revokes
//! that route's inline configuration authority. Existing list setup remains an empty-list state.

#![forbid(unsafe_code)]

mod action;
mod conversation;
mod host_service;
mod localization;
mod message;
mod search;
mod state;
mod text;
mod transport;
mod view;

pub use action::*;
pub use conversation::*;
pub use host_service::*;
pub use localization::*;
pub use message::*;
pub use search::*;
pub use state::*;
pub use text::*;
pub use transport::*;
pub use view::*;

/// Reserved Invoke entry for manifest-declared Settings actions.
pub const SETTINGS_ENTRY_ID: &str = "nanika.settings";
