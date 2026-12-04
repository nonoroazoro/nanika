use std::sync::mpsc::SyncSender;

use nanika_protocol::{FrameError, Message};

/// Each producer owns its write acknowledgement; replies cannot cross callers.
pub(crate) struct ExtensionWrite {
    pub(crate) message: Message,
    pub(crate) completion: SyncSender<Result<(), FrameError>>
}
