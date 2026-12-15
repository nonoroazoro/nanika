//! Chat extension domain. Provider-specific CLI and native-session integration belongs here,
//! while declarative presentation and permission admission remain shared host contracts.

#![forbid(unsafe_code)]

extern crate self as nanika_extension_chat;

#[path = "Provider.rs"]
mod provider;
pub use provider::Provider;

#[path = "ProviderSettings.rs"]
mod provider_settings;
pub use provider_settings::ProviderSettings;
#[path = "ChatConfig.rs"]
mod chat_config;
pub use chat_config::ChatConfig;

#[path = "ProviderDetection.rs"]
mod provider_detection;
pub use provider_detection::ProviderDetection;

#[path = "ProviderInstallation.rs"]
mod provider_installation;
pub use provider_installation::ProviderInstallation;

#[path = "ProviderDiscovery.rs"]
mod provider_discovery;
pub use provider_discovery::ProviderDiscovery;

pub mod antigravity;
pub mod claude;
pub mod codex;
pub(crate) mod jsonrpc;
#[path = "PendingPromptQueue.rs"]
mod pending_prompt_queue;
#[path = "PermissionResponder.rs"]
mod permission_responder;
pub(crate) use pending_prompt_queue::PendingPromptQueue;
pub mod proxy_probe;
pub mod session;
pub use permission_responder::PermissionResponder;
#[path = "ProviderAccount.rs"]
mod provider_account;

pub use provider_account::ProviderAccount;

#[path = "SavedProviderSession.rs"]
mod saved_provider_session;
pub use saved_provider_session::SavedProviderSession;
#[path = "SessionStateChange.rs"]
mod session_state_change;
pub use session_state_change::SessionStateChange;
#[path = "SessionState.rs"]
mod session_state;
pub use session_state::SessionState;

pub(crate) mod adapter_support;
pub use adapter_support::describe_permission_input;

#[path = "ProviderAdapter.rs"]
mod provider_adapter;
pub use provider_adapter::ProviderAdapter;
#[path = "ProviderCapabilities.rs"]
mod provider_capabilities;
pub use provider_capabilities::ProviderCapabilities;
#[path = "ProviderDiscoverySpec.rs"]
mod provider_discovery_spec;
pub use provider_discovery_spec::ProviderDiscoverySpec;
#[path = "HistoryLaunchContext.rs"]
mod history_launch_context;
pub use history_launch_context::HistoryLaunchContext;
#[path = "ProviderInput.rs"]
mod provider_input;
pub use provider_input::ProviderInput;
#[path = "SessionLaunchContext.rs"]
mod session_launch_context;
pub use session_launch_context::SessionLaunchContext;

#[path = "ProviderMessage.rs"]
mod provider_message;
pub use provider_message::{ProviderMessage, compact_excerpt, sanitize_metadata};

#[path = "MessageAttachment.rs"]
mod message_attachment;
pub use message_attachment::MessageAttachment;

#[path = "ProviderPrompt.rs"]
mod provider_prompt;
pub use provider_prompt::ProviderPrompt;

#[path = "StoredText.rs"]
mod stored_text;
pub use stored_text::StoredText;

#[path = "ProviderSelect.rs"]
mod provider_select;
pub use provider_select::ProviderSelect;

#[path = "ProviderChoice.rs"]
mod provider_choice;
pub use provider_choice::ProviderChoice;

#[path = "ProviderMode.rs"]
mod provider_mode;
pub use provider_mode::ProviderMode;

#[path = "ProviderModes.rs"]
mod provider_modes;
pub use provider_modes::ProviderModes;

#[path = "ProviderSessionSnapshot.rs"]
mod provider_session_snapshot;
pub use provider_session_snapshot::ProviderSessionSnapshot;

#[path = "ProviderHistoryEntry.rs"]
mod provider_history_entry;
pub use provider_history_entry::ProviderHistoryEntry;

#[path = "ProviderHistoryPage.rs"]
mod provider_history_page;
pub use provider_history_page::ProviderHistoryPage;

#[path = "ProviderToolStatus.rs"]
mod provider_tool_status;
pub use provider_tool_status::ProviderToolStatus;

#[path = "ProviderTurnOutcome.rs"]
mod provider_turn_outcome;
pub use provider_turn_outcome::ProviderTurnOutcome;

#[path = "ProviderPermission.rs"]
mod provider_permission;
pub use provider_permission::ProviderPermission;

#[path = "ProviderPermissionOption.rs"]
mod provider_permission_option;
pub use provider_permission_option::ProviderPermissionOption;

#[path = "ProviderPermissionDecision.rs"]
mod provider_permission_decision;
pub use provider_permission_decision::ProviderPermissionDecision;

#[cfg(test)]
#[path = "../tests/support/duplex.rs"]
pub(crate) mod test_duplex;
