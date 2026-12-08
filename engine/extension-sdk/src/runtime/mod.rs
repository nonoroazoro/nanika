use std::sync::{Arc, atomic::AtomicBool, mpsc};

use nanika_protocol::{FrameError, Message};

pub(crate) enum _RuntimeInput<E> {
    Protocol {
        message: Box<Message>,
        cancelled: Option<Arc<AtomicBool>>
    },
    ProtocolClosed,
    ProtocolError(FrameError),
    Extension(E)
}

/// Creates a bounded `(EventSender, EventReceiver)` channel for extension background workers.
pub fn event_channel<E>(capacity: usize) -> (EventSender<E>, EventReceiver<E>) {
    let (sender, receiver) = mpsc::sync_channel(capacity);
    (
        EventSender { _sender: sender },
        EventReceiver {
            _receiver: receiver
        }
    )
}

#[path = "EventReceiver.rs"]
mod event_receiver;
#[path = "EventSender.rs"]
mod event_sender;
#[path = "ExtensionContext.rs"]
mod extension_context;
#[path = "ExtensionError.rs"]
mod extension_error;
#[path = "ExtensionHandler.rs"]
mod extension_handler;
#[path = "ExtensionRuntime.rs"]
mod extension_runtime;
#[path = "ProtocolSender.rs"]
mod protocol_sender;

pub use event_receiver::EventReceiver;
pub use event_sender::EventSender;
pub use extension_context::ExtensionContext;
pub use extension_error::ExtensionError;
pub use extension_handler::ExtensionHandler;
pub use extension_runtime::ExtensionRuntime;
pub use protocol_sender::ProtocolSender;
