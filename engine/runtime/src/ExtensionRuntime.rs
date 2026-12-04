use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nanika_extension_package::ExtensionProtocol;
use nanika_protocol::ExtensionConfiguration;

use crate::{
    ExtensionInterruption, ExtensionLimits, ExtensionProcess, ExtensionRuntimeInvocation,
    HostServiceHandler, SupervisorError
};

/// Protocol-aware process supervisor shared by built-in and external extensions.
pub struct ExtensionRuntime(Box<ExtensionProcess>);

impl From<ExtensionProcess> for ExtensionRuntime {
    fn from(process: ExtensionProcess) -> Self {
        Self(Box::new(process))
    }
}

impl ExtensionRuntime {
    pub(crate) fn background_work(&self) -> Arc<AtomicBool> {
        self.0.background_work()
    }

    pub(crate) fn set_localization(
        &mut self,
        resources: Option<Arc<nanika_localization::ResourceSet>>
    ) {
        self.0.set_localization(resources);
    }
    pub(crate) fn observe_exit(&self, observer: Arc<dyn Fn(String) + Send + Sync>) {
        self.0.observe_exit(observer)
    }

    pub(crate) fn set_shutdown_signal(&mut self, signal: Arc<AtomicBool>) {
        self.0.set_shutdown_signal(signal)
    }

    pub fn spawn_with(
        protocol: ExtensionProtocol,
        program: impl AsRef<Path>,
        arguments: impl IntoIterator<Item = OsString>,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        limits: ExtensionLimits
    ) -> io::Result<Self> {
        protocol
            .validate()
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        ExtensionProcess::spawn_command(
            crate::ExtensionCommand {
                program: program.as_ref().to_path_buf(),
                arguments: arguments.into_iter().collect(),
                environment: environment.into_iter().collect()
            },
            limits
        )
        .map(Self::from)
    }

    pub(crate) fn set_candidate_notifier(&mut self, notify: Arc<dyn Fn() + Send + Sync>) {
        self.0.set_candidate_notifier(notify);
    }

    pub(crate) fn set_view_invalidation_notifier(
        &mut self,
        notify: Arc<dyn Fn(nanika_protocol::TextInvalidation) + Send + Sync>
    ) {
        self.0.set_view_invalidation_notifier(notify);
    }

    pub(crate) fn set_host_services(
        &mut self,
        extension_id: String,
        host_services: Arc<dyn HostServiceHandler>
    ) {
        self.0.set_host_services(extension_id, host_services);
    }

    pub fn initialize(&mut self, request_id: impl Into<String>) -> Result<(), SupervisorError> {
        self.initialize_with_configuration(request_id, ExtensionConfiguration::default())
    }

    pub(crate) fn set_state_service(
        &mut self,
        extension_id: String,
        instance: Arc<crate::ExtensionInstance>,
        access: Option<crate::ExtensionStateAccess>
    ) -> io::Result<()> {
        self.0.set_state_service(extension_id, instance, access)
    }

    pub fn initialize_with_configuration(
        &mut self,
        request_id: impl Into<String>,
        configuration: ExtensionConfiguration
    ) -> Result<(), SupervisorError> {
        self.0
            .initialize_with_configuration(request_id, configuration)
    }

    pub fn apply_configuration(
        &mut self,
        request_id: impl Into<String>,
        configuration: ExtensionConfiguration
    ) -> Result<(), SupervisorError> {
        self.0.apply_configuration(request_id, configuration)
    }

    pub(crate) fn start_configuration_update(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        progress: crate::ConfigurationProgressHandler,
        completion: crate::ConfigurationCompletion
    ) {
        self.0
            .start_configuration_update(request_id, configuration, progress, completion)
    }

    pub(crate) fn start_text_read(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        read: nanika_protocol::SourceRead,
        completion: crate::TextReadCompletion
    ) {
        self.0
            .start_text_read(request_id, generation, view_id, read, completion)
    }

    pub(crate) fn start_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        completion: crate::RefreshCompletion
    ) {
        self.0.start_refresh(request_id, generation, completion)
    }

    pub(crate) fn read_catalog(
        &mut self,
        request_id: String
    ) -> Result<nanika_protocol::CatalogBatch, SupervisorError> {
        self.0.read_catalog(request_id)
    }

    pub(crate) fn acknowledge_catalog(&mut self, transaction: u64) -> Result<(), SupervisorError> {
        self.0.acknowledge_catalog(transaction)
    }

    pub fn query_incremental(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        query: impl Into<String>,
        publish: impl FnMut(nanika_protocol::CandidateUpdate) -> Result<(), SupervisorError>,
        should_cancel: impl FnMut() -> bool
    ) -> Result<bool, SupervisorError> {
        self.0
            .query_incremental(request_id, generation, query, true, publish, should_cancel)
    }

    pub(crate) fn prepare_entries(
        &mut self,
        generation: u64,
        entry_ids: Vec<String>
    ) -> Result<(), SupervisorError> {
        self.0.prepare_entries(generation, entry_ids)
    }

    pub fn invoke_interruptible(
        &mut self,
        invocation: ExtensionRuntimeInvocation,
        interruption: impl FnMut() -> ExtensionInterruption
    ) -> Result<nanika_protocol::NavigationEffect, SupervisorError> {
        self.0.invoke_interruptible(
            invocation.request_id,
            invocation.generation,
            invocation.entry_id,
            invocation.action_id,
            interruption
        )
    }

    pub fn ensure_running(&mut self) -> Result<(), SupervisorError> {
        self.0.ensure_running()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn view_event_interruptible(
        &mut self,
        request_id: impl Into<String>,
        generation: u64,
        view_id: impl Into<String>,
        revision: u64,
        event: nanika_protocol::ViewEvent,
        interruption: impl FnMut() -> ExtensionInterruption
    ) -> Result<
        (
            u64,
            nanika_protocol::NavigationEffect,
            Option<nanika_protocol::View>
        ),
        SupervisorError
    > {
        self.0.view_event_interruptible(
            request_id,
            generation,
            view_id,
            revision,
            event,
            interruption
        )
    }

    pub(crate) fn close_view(
        &mut self,
        request_id: impl Into<String>,
        view_id: impl Into<String>
    ) -> Result<(), SupervisorError> {
        self.0.close_view(request_id, view_id)
    }

    /// Read after cleanup has drained diagnostic output.
    pub(crate) fn failure_details(&self) -> Option<String> {
        {
            let stderr = self.0.stderr_tail();
            (!stderr.trim().is_empty()).then(|| format!("stderr: {stderr}"))
        }
    }

    pub fn terminate(&mut self) -> io::Result<()> {
        self.0.terminate()
    }

    pub fn shutdown(&mut self) -> Result<(), SupervisorError> {
        self.0.shutdown()
    }
}
