use std::sync::atomic::AtomicU64;
use std::sync::{Condvar, Mutex, RwLock};

use nanika_extension_sdk::EventSender;

use crate::{ApplicationConfig, ApplicationEntry, DiscoveryEvent};

pub(crate) struct DiscoveryServices<'a> {
    pub(crate) config: &'a RwLock<ApplicationConfig>,
    pub(crate) entries: &'a RwLock<std::collections::HashMap<String, ApplicationEntry>>,
    pub(crate) events: &'a EventSender<DiscoveryEvent>,
    pub(crate) icon_wake: &'a (Mutex<crate::EntryPriority>, Condvar),
    pub(crate) cancelled_through: &'a AtomicU64
}
