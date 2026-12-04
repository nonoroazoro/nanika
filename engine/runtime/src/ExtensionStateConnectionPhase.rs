use std::sync::{Arc, atomic::AtomicBool};

#[derive(Default)]
pub(crate) enum ExtensionStateConnectionPhase {
    #[default]
    Uninitialized,
    Open(Box<crate::ExtensionStateDispatcher>),
    Closing(Option<Arc<AtomicBool>>)
}
