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
//! Configuration is host-managed in `config/extensions/<id>/settings.jsonc`; the ordinary
//! state service uses one independent `extension-data/<id>/state.db` per extension.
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

#[path = "ConversationView.rs"]
mod conversation_view;
pub use conversation_view::*;
#[path = "ConversationMessage.rs"]
mod conversation_message;
pub use conversation_message::ConversationMessage;
#[path = "ConversationMessageRole.rs"]
mod conversation_message_role;
pub use conversation_message_role::ConversationMessageRole;
#[path = "ConversationMessageSeverity.rs"]
mod conversation_message_severity;
pub use conversation_message_severity::ConversationMessageSeverity;
#[path = "ConversationTextInput.rs"]
mod conversation_text_input;
pub use conversation_text_input::ConversationTextInput;
#[path = "ConversationPermission.rs"]
mod conversation_permission;
pub use conversation_permission::ConversationPermission;
#[path = "ConversationPermissionOption.rs"]
mod conversation_permission_option;
pub use conversation_permission_option::ConversationPermissionOption;
#[path = "ConversationOperation.rs"]
mod conversation_operation;
pub use conversation_operation::ConversationOperation;
#[path = "ConversationOperationState.rs"]
mod conversation_operation_state;
pub use conversation_operation_state::ConversationOperationState;
#[path = "ConversationSelect.rs"]
mod conversation_select;
pub use conversation_select::ConversationSelect;
#[path = "ConversationEvent.rs"]
mod conversation_event;
pub use conversation_event::ConversationEvent;

#[path = "ExtensionStateFailureKind.rs"]
mod extension_state_failure_kind;
#[path = "ExtensionStateRequest.rs"]
mod extension_state_request;
#[path = "ExtensionStateResponse.rs"]
mod extension_state_response;
pub use extension_state_failure_kind::ExtensionStateFailureKind;
pub use extension_state_request::ExtensionStateRequest;
pub use extension_state_response::ExtensionStateResponse;

#[path = "ProtocolError.rs"]
mod protocol_error;
pub use protocol_error::ProtocolError;

#[path = "Action.rs"]
mod action;
#[path = "ActionIcon.rs"]
mod action_icon;
pub use action_icon::*;
#[path = "ActionInvocation.rs"]
mod action_invocation;
#[path = "ActionShortcut.rs"]
mod action_shortcut;
pub use action_shortcut::*;
#[path = "ShortcutKey.rs"]
mod shortcut_key;
pub use shortcut_key::*;
#[path = "ShortcutModifier.rs"]
mod shortcut_modifier;
pub use shortcut_modifier::*;
#[path = "ActionStyle.rs"]
mod action_style;
#[path = "Candidate.rs"]
mod candidate;
#[path = "CandidateKind.rs"]
mod candidate_kind;
#[path = "CandidateSubtitle.rs"]
mod candidate_subtitle;
#[path = "ClipboardContent.rs"]
mod clipboard_content;
mod constants;
#[path = "TextChunk.rs"]
mod text_chunk;
#[path = "TextDocument.rs"]
mod text_document;
#[path = "TextDocumentIndex.rs"]
mod text_document_index;
#[path = "TextRead.rs"]
mod text_read;
pub use text_chunk::*;
pub use text_document::*;
pub use text_document_index::*;
pub use text_read::*;
#[path = "SystemAction.rs"]
mod system_action;
pub use system_action::*;
#[path = "DetailContent.rs"]
mod detail_content;
#[path = "DetailView.rs"]
mod detail_view;
#[path = "IntegerLimit.rs"]
mod integer_limit;
pub use integer_limit::*;
#[path = "ExtensionConfiguration.rs"]
mod extension_configuration;
#[path = "FrameBuffer.rs"]
mod frame_buffer;
#[path = "FrameError.rs"]
mod frame_error;
mod framing;
#[path = "HostServiceRequest.rs"]
mod host_service_request;
#[path = "HostServiceResponse.rs"]
mod host_service_response;
#[path = "IconReference.rs"]
mod icon_reference;
#[path = "IconSource.rs"]
mod icon_source;
#[path = "ImageSource.rs"]
mod image_source;
#[path = "LaunchArguments.rs"]
mod launch_arguments;
#[path = "LaunchDescriptor.rs"]
mod launch_descriptor;
#[path = "ListItem.rs"]
mod list_item;
#[path = "ListLayout.rs"]
mod list_layout;
#[path = "ListSection.rs"]
mod list_section;
#[path = "ListView.rs"]
mod list_view;
#[path = "Message.rs"]
mod message;
#[path = "NavigationEffect.rs"]
mod navigation_effect;
#[path = "View.rs"]
mod view;
#[path = "ViewEvent.rs"]
mod view_event;
#[path = "ViewFile.rs"]
mod view_file;
#[path = "ViewFilter.rs"]
mod view_filter;
#[path = "ViewFilterOption.rs"]
mod view_filter_option;
#[path = "ViewItemIcon.rs"]
mod view_item_icon;
pub use view_file::ViewFile;
#[path = "ViewMetadata.rs"]
mod view_metadata;

pub use action::*;
pub use action_invocation::*;
pub use action_style::*;
pub use candidate::*;
pub use candidate_kind::*;
pub use candidate_subtitle::*;
pub use clipboard_content::*;
pub use constants::*;
pub use detail_content::*;
pub use detail_view::*;
pub use extension_configuration::*;
pub use frame_error::*;
pub use framing::*;
pub use host_service_request::*;
pub use host_service_response::*;
#[path = "HostServiceFailure.rs"]
mod host_service_failure;
pub use host_service_failure::HostServiceFailure;
#[path = "HostServiceFailureKind.rs"]
mod host_service_failure_kind;
pub use host_service_failure_kind::HostServiceFailureKind;
pub use icon_reference::*;
pub use icon_source::*;
pub use image_source::*;
pub use launch_arguments::*;
pub use launch_descriptor::*;
pub use list_item::*;
pub use list_layout::*;
pub use list_section::*;
pub use list_view::*;
pub use message::*;
pub use navigation_effect::*;
pub use view::*;
pub use view_event::*;
pub use view_filter::*;
pub use view_filter_option::*;
pub use view_item_icon::*;
pub use view_metadata::*;

#[path = "OperationProgress.rs"]
mod operation_progress;
pub use operation_progress::*;

#[path = "CandidateUpdate.rs"]
mod candidate_update;
pub use candidate_update::CandidateUpdate;

#[path = "CatalogBatch.rs"]
mod catalog_batch;
pub use catalog_batch::CatalogBatch;
#[path = "CatalogPublisher.rs"]
mod catalog_publisher;
pub use catalog_publisher::CatalogPublisher;
#[path = "CatalogPublication.rs"]
mod catalog_publication;
use catalog_publication::CatalogPublication;

#[path = "ListSelection.rs"]
mod list_selection;
pub use list_selection::*;

#[path = "TextInvalidation.rs"]
mod text_invalidation;
pub use text_invalidation::TextInvalidation;

/// Reserved Invoke entry for manifest-declared Settings actions.
pub const SETTINGS_ENTRY_ID: &str = "nanika.settings";

#[path = "TranslatedText.rs"]
mod translated_text;
pub use translated_text::{TranslatedText, canonical_language_tag};
#[path = "LocalizedText.rs"]
mod localized_text;
pub use localized_text::*;
#[path = "MessageReference.rs"]
mod message_reference;
pub use message_reference::*;
#[path = "MessageArgument.rs"]
mod message_argument;
pub use message_argument::*;
#[path = "MessageArguments.rs"]
mod message_arguments;
pub use message_arguments::*;

#[path = "PresentationGroup.rs"]
mod presentation_group;
pub use presentation_group::PresentationGroup;

#[path = "ViewMetadataValue.rs"]
mod view_metadata_value;
pub use view_metadata_value::ViewMetadataValue;

#[path = "ViewConfigurationControl.rs"]
mod view_configuration_control;
pub use view_configuration_control::ViewConfigurationControl;
#[path = "ViewSetup.rs"]
mod view_setup;
pub use view_setup::ViewSetup;

#[path = "ConversationAttachment.rs"]
mod conversation_attachment;
pub use conversation_attachment::ConversationAttachment;
#[path = "ConversationMessageDetails.rs"]
mod conversation_message_details;
pub use conversation_message_details::ConversationMessageDetails;

#[path = "ConversationPromptPart.rs"]
mod conversation_prompt_part;
pub use conversation_prompt_part::ConversationPromptPart;

#[path = "TranscriptSource.rs"]
mod transcript_source;
pub use transcript_source::TranscriptSource;

#[path = "TranscriptRead.rs"]
mod transcript_read;
pub use transcript_read::TranscriptRead;

#[path = "TranscriptEntry.rs"]
mod transcript_entry;
pub use transcript_entry::TranscriptEntry;

#[path = "SourceRead.rs"]
mod source_read;
pub use source_read::SourceRead;

#[path = "SourceChunk.rs"]
mod source_chunk;
pub use source_chunk::SourceChunk;
