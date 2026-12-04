use crate::ExtensionRuntime;
use nanika_extension_package::ExtensionActivation;

/// Process ownership is transferred to the worker, including creation and initialization.
pub struct ExtensionRuntimeSource {
    pub state_access: Option<crate::ExtensionStateAccess>,
    pub localization: Option<std::sync::Arc<nanika_localization::ResourceSet>>,
    pub activation: ExtensionActivation,
    pub start: Box<dyn FnOnce() -> std::io::Result<ExtensionRuntime> + Send>
}

impl ExtensionRuntimeSource {
    pub(crate) fn is_deferred(&self) -> bool {
        self.activation == ExtensionActivation::OnDemand
    }

    pub(crate) fn start(self) -> std::io::Result<ExtensionRuntime> {
        (self.start)()
    }
}
