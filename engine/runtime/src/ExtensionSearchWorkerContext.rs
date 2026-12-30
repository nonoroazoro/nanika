use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::{ExtensionNotifier, HostServiceHandler, RuntimeViewInvalidation};

pub(crate) struct ExtensionSearchWorkerContext {
    pub(crate) notifier: ExtensionNotifier,
    pub(crate) host_services: Option<Arc<dyn HostServiceHandler>>,
    pub(crate) view_invalidations: Arc<std::sync::Mutex<HashMap<String, RuntimeViewInvalidation>>>,
    pub(crate) command_preferences: BTreeMap<String, nanika_config::CommandPreference>
}
