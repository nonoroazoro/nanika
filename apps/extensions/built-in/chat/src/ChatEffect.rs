use std::path::PathBuf;

use nanika_extension_chat::ChatConfig;
use nanika_extension_chat::Provider;
use nanika_extension_chat::session::{SessionCommand, SessionLocator};
use nanika_platform::ResolvedExecutable;
use nanika_protocol::Message;

/// Explicit side effect emitted by `ChatProcess` for the extension loop.
pub(crate) enum ChatEffect {
    SendMessage(Message),
    StartDiscovery(ChatConfig),
    CancelDiscovery,
    StartSession {
        owner: u64,
        provider: Provider,
        executable: ResolvedExecutable,
        proxy: Option<String>,
        directory: PathBuf,
        initial: Option<SessionLocator>
    },
    SendCommand {
        owner: u64,
        command: SessionCommand
    },
    CloseSession {
        owner: u64
    },
    RequestHistory {
        owner: u64,
        command: SessionCommand
    },
    TransferHistoryOwner {
        previous: u64,
        current: u64
    },
    CloseHistory,
    TestProxy {
        request_id: String,
        generation: u64,
        proxy: String
    },
    DiagnoseProxy {
        owner: u64,
        proxy: String,
        error: String
    }
}
