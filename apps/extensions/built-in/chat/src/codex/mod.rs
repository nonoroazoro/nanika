//! Installed Codex App Server wire protocol. Process lifetime remains the worker's policy.

pub(crate) use crate::jsonrpc::{
    JsonRpcConnection as CodexConnection, JsonRpcError as CodexRpcError,
    JsonRpcMessage as CodexMessage
};

pub(crate) fn open_connection<R, W>(
    reader: R,
    writer: W,
    limit: std::num::NonZeroUsize
) -> CodexConnection<R, W>
where
    R: futures_lite::io::AsyncRead + Unpin,
    W: futures_lite::io::AsyncWrite + Unpin
{
    CodexConnection::bare(reader, writer, limit, "Codex")
}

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

#[cfg(test)]
#[path = "../../tests/codex/CodexConnection.rs"]
mod codex_connection_tests;
