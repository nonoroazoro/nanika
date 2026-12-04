//! Installed Codex App Server wire protocol. Process lifetime remains the worker's policy.

#[path = "CodexConnection.rs"]
mod codex_connection;
pub(crate) use codex_connection::CodexConnection;

#[path = "CodexMessage.rs"]
mod codex_message;
pub(crate) use codex_message::CodexMessage;

#[path = "CodexRpcError.rs"]
mod codex_rpc_error;
pub(crate) use codex_rpc_error::CodexRpcError;

mod account;
mod approval;
#[path = "ApprovalChoices.rs"]
mod approval_choices;
#[path = "CodexDraft.rs"]
mod codex_draft;
#[path = "CodexSession.rs"]
mod codex_session;
#[path = "CodexSettings.rs"]
mod codex_settings;
mod history;
mod models;
mod session;
mod turn;
#[path = "TurnInput.rs"]
mod turn_input;
mod updates;
pub use session::run_session;

#[path = "CodexAdapter.rs"]
mod codex_adapter;
pub use codex_adapter::CodexAdapter;

mod content;

mod activity;
mod timing;

mod prompt;
