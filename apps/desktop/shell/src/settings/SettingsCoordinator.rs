use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use nanika_host::{
    ConfigurationSaveError, ConfigurationSaveReceipt, OperationError, OperationErrorCode as Code,
    RuntimeService
};
use nanika_localization::LocalizationSnapshot;
use nanika_protocol::OperationProgress;

use super::settings_delivery::{SettingsDelivery, deliver, run_delivery};
use super::{
    ExtensionSettings, HostPreferencesState, SaveCommandPreferenceRequest, SaveSettingsRequest,
    SettingsActionRequest, SettingsApplicationUpdate, SettingsApplications, SettingsEvent,
    SettingsNavigation, SettingsOperationError, SettingsSaveResult, SettingsSearchEntry,
    SettingsSnapshot, general_settings, validate_settings_request
};
use crate::{OperationGuard, OperationKind, ShellLifecycle};

/// Coordinates all Settings channel deliveries, configuration saves, and snapshots independently of Launcher.
pub(crate) struct SettingsCoordinator {
    _lifecycle: Arc<ShellLifecycle>,
    _runtime: Arc<Mutex<Option<Arc<RuntimeService>>>>,
    _operation_lock: Mutex<()>,
    _next_request: AtomicU64,
    _applications: Arc<Mutex<SettingsApplications>>,
    _wakes: SyncSender<SettingsDelivery>,
    _dispatcher: Mutex<Option<JoinHandle<()>>>,
    _shutdown: AtomicBool
}

impl SettingsCoordinator {
    pub(crate) fn new(
        lifecycle: Arc<ShellLifecycle>,
        localization: LocalizationSnapshot
    ) -> Result<Self, String> {
        let runtime = Arc::new(Mutex::new(None));
        let mut apps = SettingsApplications::default();
        apps.localization = localization;
        let applications = Arc::new(Mutex::new(apps));
        let (wakes, receiver) = mpsc::sync_channel(1);
        let worker_runtime = Arc::clone(&runtime);
        let worker_applications = Arc::clone(&applications);
        let dispatcher = std::thread::Builder::new()
            .name("nanika-settings-delivery".to_owned())
            .spawn(move || run_delivery(&worker_runtime, &worker_applications, receiver))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            _lifecycle: lifecycle,
            _runtime: runtime,
            _operation_lock: Mutex::new(()),
            _next_request: AtomicU64::new(1),
            _applications: applications,
            _wakes: wakes,
            _dispatcher: Mutex::new(Some(dispatcher)),
            _shutdown: AtomicBool::new(false)
        })
    }

    pub(crate) fn install_runtime(&self, runtime: Arc<RuntimeService>) {
        *self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(runtime);
        self.wake();
    }

    pub(crate) fn wake_sender(&self) -> SyncSender<SettingsDelivery> {
        self._wakes.clone()
    }

    pub(crate) fn wake(&self) {
        if matches!(
            self._wakes.try_send(SettingsDelivery::Wake),
            Err(TrySendError::Disconnected(_))
        ) {
            tracing::error!("settings delivery worker is closed");
        }
    }

    pub(crate) fn publish_localization(&self, localization: LocalizationSnapshot) {
        {
            let mut apps = self
                ._applications
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if localization.revision <= apps.localization.revision {
                return;
            }
            apps.localization = localization;
        }
        self.wake();
    }

    pub(crate) fn subscribe(&self, session_id: u64, updates: tauri::ipc::Channel<SettingsEvent>) {
        self._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .subscribe(session_id, updates);
    }

    pub(crate) fn active_session_id(&self) -> Option<u64> {
        let apps = self
            ._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        apps.updates.as_ref().map(|_| apps.session_id)
    }

    pub(crate) fn read_settings(
        &self,
        host: HostPreferencesState,
        navigation: SettingsNavigation,
        maximized: bool
    ) -> Result<SettingsSnapshot, OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::SettingsRead)?;
        // Only configuration persistence is serialized here; discovery never holds this lock.
        let _settings = self
            ._operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| {
                OperationError::with_detail(
                    Code::SettingsReadFailed,
                    "Nanika is still starting. Try loading Settings again."
                )
            })?;
        let mut applications = self
            ._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        applications.refresh_lifecycle(&runtime);
        let extensions = applications
            .lifecycle
            .iter()
            .map(|entry| ExtensionSettings {
                icon_url: entry.icon_url.clone(),
                configuration: entry.configuration.clone(),
                commands: entry.commands.clone(),
                info: entry.info.clone(),
                application: applications.latest.get(&entry.info.id).cloned()
            })
            .collect();
        Ok(SettingsSnapshot {
            navigation,
            lifecycle_revision: applications.lifecycle_revision,
            maximized,
            version: env!("CARGO_PKG_VERSION"),
            resource_origin: crate::resource_protocol::origin().to_owned(),
            session_id: applications.session_id,
            platform: nanika_platform::target_platform(),
            localization: host.localization,
            general: host.preferences,
            shortcut_error: host.shortcut_error,
            general_sections: general_settings::sections(),
            extensions
        })
    }

    pub(crate) fn search_settings(&self, query: &str) -> Vec<SettingsSearchEntry> {
        let catalog = {
            let applications = self
                ._applications
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            Arc::clone(&applications.search)
        };
        catalog.search(query)
    }

    pub(crate) fn validate_destination(&self, extension_id: &str) -> Result<(), String> {
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or("Nanika is still starting.")?;
        if runtime
            .extension_info()
            .iter()
            .any(|extension| extension.id == extension_id)
        {
            Ok(())
        } else {
            Err("Settings destination is not an installed extension.".into())
        }
    }

    /// Validates a directory property against runtime configuration without building a full snapshot.
    pub(crate) fn validate_directory_property(
        &self,
        extension_id: &str,
        key: &str,
        single_item_only: bool
    ) -> Result<u64, OperationError> {
        Self::_validate_directory_key(extension_id, key)?;
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        Self::directory_property_on(&runtime, extension_id, key, single_item_only, None)
    }

    /// Validates a picked directory path against the extension's directory property schema.
    pub(crate) fn validate_directory_value(
        &self,
        extension_id: &str,
        key: &str,
        single_item_only: bool,
        path: &str
    ) -> Result<u64, OperationError> {
        Self::_validate_directory_key(extension_id, key)?;
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        Self::directory_property_on(
            &runtime,
            extension_id,
            key,
            single_item_only,
            Some(&serde_json::json!([path]))
        )
    }

    pub(crate) fn directory_property_on(
        runtime: &RuntimeService,
        extension_id: &str,
        key: &str,
        single_item_only: bool,
        value: Option<&serde_json::Value>
    ) -> Result<u64, OperationError> {
        let (revision, schema) = runtime
            .configuration_property_schema(extension_id, key)
            .filter(|(_, schema)| {
                schema.is_directory_list() && (!single_item_only || schema.max_items == Some(1))
            })
            .ok_or_else(|| OperationError::new(Code::DirectorySettingUnavailable))?;
        if let Some(value) = value {
            schema.validate_value(value).map_err(|detail| {
                OperationError::with_detail(Code::DirectoryPathInvalid, detail)
            })?;
        }
        Ok(revision)
    }

    pub(crate) fn save_settings(
        &self,
        request: SaveSettingsRequest,
        progress: impl Fn(SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<
        (
            SettingsApplicationUpdate,
            ConfigurationSaveReceipt,
            OperationGuard
        ),
        ConfigurationSaveError
    > {
        let operation = OperationGuard::acquire(&self._lifecycle, OperationKind::ConfigurationSave)
            .map_err(ConfigurationSaveError::rejected)?;
        validate_settings_request(&request).map_err(ConfigurationSaveError::rejected)?;
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| {
                ConfigurationSaveError::rejected(OperationError::new(Code::RuntimeUnavailable))
            })?;
        let extension_id = request.extension_id;
        let key = request.key;
        let value = request.value;
        let runtime_submit = Arc::clone(&runtime);
        let (update, receipt) = self.begin_configuration_save(
            &runtime,
            extension_id.clone(),
            key.clone(),
            progress,
            || Ok(()),
            move |id, progress_cb| {
                runtime_submit.save_configuration(
                    &extension_id,
                    format!("settings-{id}"),
                    key,
                    value,
                    progress_cb
                )
            }
        )?;
        Ok((update, receipt, operation))
    }

    pub(crate) fn save_command_preference(
        &self,
        request: SaveCommandPreferenceRequest
    ) -> Result<nanika_host::RuntimeExtensionCommand, OperationError> {
        let _operation =
            OperationGuard::acquire(&self._lifecycle, OperationKind::ConfigurationSave)?;
        if !nanika_foundation::is_valid_extension_id(&request.extension_id)
            || request.command.is_empty()
            || request.command.len() > 128
            || (request.enabled.is_none() && request.require_confirmation.is_none())
        {
            return Err(OperationError::new(Code::InvalidConfiguration));
        }
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        let updated = runtime.save_command_preference(
            &request.extension_id,
            &request.command,
            request.enabled,
            request.require_confirmation
        )?;
        self.wake();
        Ok(updated)
    }

    /// Shared save transaction initializer across Settings, configuration menus, and directory pickers.
    pub(crate) fn begin_configuration_save(
        &self,
        runtime: &RuntimeService,
        extension_id: String,
        key: String,
        progress: impl Fn(SettingsApplicationUpdate) + Send + Sync + 'static,
        before_submit: impl FnOnce() -> Result<(), ConfigurationSaveError>,
        start: impl FnOnce(
            u64,
            Arc<dyn Fn(OperationProgress) + Send + Sync>
        ) -> Result<ConfigurationSaveReceipt, ConfigurationSaveError>
    ) -> Result<(SettingsApplicationUpdate, ConfigurationSaveReceipt), ConfigurationSaveError> {
        let delivery = {
            let _settings = self
                ._operation_lock
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            before_submit()?;
            let id = self._next_request.fetch_add(1, Ordering::Relaxed);
            let update = SettingsApplicationUpdate {
                request_id: id,
                extension_id: extension_id.clone(),
                resource_scope: runtime.localization_scope(&extension_id),
                key,
                result: SettingsSaveResult::Running { progress: None }
            };
            let pending = update.clone();
            let receipt = start(
                id,
                Arc::new(move |value| {
                    let mut next = pending.clone();
                    next.result = SettingsSaveResult::Running {
                        progress: Some(value)
                    };
                    progress(next);
                })
            )?;
            let delivery = self
                ._applications
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .record(update.clone());
            (update, receipt, delivery)
        };
        deliver(
            &self._applications,
            delivery.2,
            "settings Channel send failed"
        );
        Ok((delivery.0, delivery.1))
    }

    pub(crate) fn complete_settings_save(
        &self,
        mut update: SettingsApplicationUpdate,
        receipt: ConfigurationSaveReceipt
    ) -> Result<(), SettingsOperationError> {
        let result = receipt.wait();
        let error = match &result {
            Ok(outcome) => outcome
                .error
                .clone()
                .map(SettingsOperationError::Configuration),
            Err(error) => Some(SettingsOperationError::Configuration(
                ConfigurationSaveError::unconfirmed(error.clone())
            ))
        };
        if let Some(error) = &error {
            tracing::error!(
                extension_id = update.extension_id,
                ?error,
                "settings operation failed"
            );
        }
        update.result = result.into();
        self.publish_application(update);
        error.map_or(Ok(()), Err)
    }

    pub(crate) fn invoke_settings_action(
        &self,
        request: SettingsActionRequest
    ) -> Result<(), OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::SettingsAction)?;
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        runtime.invoke_settings_action(
            &request.extension_id,
            request.instance_id,
            &request.action_id,
            if request.confirmed {
                nanika_protocol::ActionInvocation::Confirmed
            } else {
                nanika_protocol::ActionInvocation::Explicit
            }
        )
    }

    pub(crate) fn set_extension_enabled(
        &self,
        extension_id: &str,
        enabled: bool
    ) -> Result<(), nanika_host::LifecycleFailure> {
        let _operation =
            OperationGuard::acquire(&self._lifecycle, OperationKind::ExtensionLifecycle)?;
        if !nanika_foundation::is_valid_extension_id(extension_id) {
            return Err(nanika_host::LifecycleFailure::new(
                Code::ExtensionUnavailable
            ));
        }
        let runtime = self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .ok_or_else(|| nanika_host::LifecycleFailure::new(Code::RuntimeUnavailable))?;
        let receipt = runtime.set_extension_enabled(extension_id, enabled)?;
        receipt
            .recv()
            .map_err(|_| nanika_host::LifecycleFailure::new(Code::ExtensionLifecycleUnconfirmed))?
    }

    pub(crate) fn publish_application(&self, update: SettingsApplicationUpdate) {
        let delivery = self
            ._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .record(update);
        deliver(
            &self._applications,
            delivery,
            "settings Channel send failed"
        );
    }

    pub(crate) fn acknowledge_delivery(&self, delivery_id: u64) {
        let delivery = self
            ._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .acknowledge(delivery_id);
        deliver(
            &self._applications,
            delivery,
            "settings Channel send failed"
        );
    }

    pub(crate) fn settings_closed(&self) {
        if let Err(error) = self.send_event(SettingsEvent::Closed) {
            tracing::error!(%error, "settings close notification failed");
        }
    }

    pub(crate) fn shortcut_recorded(&self) {
        if let Err(error) = self.send_event(SettingsEvent::ShortcutPressed) {
            tracing::error!(%error, "settings shortcut notification failed");
        }
    }

    /// Sole synchronous writer to the Settings Channel. Drops the applications lock before sending.
    pub(crate) fn send_event(&self, event: SettingsEvent) -> Result<(), String> {
        let channel = self
            ._applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .updates
            .clone()
            .ok_or("Settings channel is unavailable.")?;
        let channel_id = channel.id();
        if let Err(error) = channel.send(event) {
            self._applications
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .disconnect(channel_id);
            return Err(error.to_string());
        }
        Ok(())
    }

    pub(crate) fn shutdown(&self) {
        if self._shutdown.swap(true, Ordering::AcqRel) {
            return;
        }
        *self
            ._runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
        if self._wakes.send(SettingsDelivery::Shutdown).is_err() {
            tracing::error!("settings delivery worker closed before shutdown was requested");
        }
        let dispatcher = self
            ._dispatcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(thread) = dispatcher
            && thread.join().is_err()
        {
            tracing::error!("settings delivery worker panicked");
        }
    }

    fn _validate_directory_key(extension_id: &str, key: &str) -> Result<(), OperationError> {
        if !nanika_foundation::is_valid_extension_id(extension_id)
            || key.is_empty()
            || key.len() > 128
        {
            return Err(OperationError::new(Code::DirectorySettingUnavailable));
        }
        Ok(())
    }
}

impl Drop for SettingsCoordinator {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
#[path = "../../tests/settings/SettingsCoordinator.rs"]
mod tests;
