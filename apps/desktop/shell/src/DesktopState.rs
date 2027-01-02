use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::TrySendError;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use nanika_host::{OperationError, OperationErrorCode as Code, RuntimeService};
use nanika_localization::{LocalizationSnapshot, PreparedResources};

use crate::launcher::{
    ConfigurationMenuOperation, ConfigurationMenuRequest, LauncherCoordinator, SearchDelivery,
    ViewInvalidationDelivery
};
use crate::localization::{LocalizationReadPermit, LocalizationResourceRequest};
use crate::settings::{
    SettingsApplicationUpdate, SettingsCoordinator, SettingsDelivery, SettingsOperationError
};
use crate::{OperationGuard, OperationKind, ShellLifecycle};

/// Thin cross-domain facade coordinating shell lifecycle, Launcher, and Settings.
pub(crate) struct DesktopState {
    _paths: nanika_storage::NanikaPaths,
    _lifecycle: Arc<ShellLifecycle>,
    _launcher: Arc<LauncherCoordinator>,
    _settings: Arc<SettingsCoordinator>,
    _localization_reads: Arc<AtomicUsize>,
    _runtime_activated: Mutex<bool>,
    _onboarding_webview_dir: Mutex<Option<std::path::PathBuf>>,
    _initializer: Mutex<Option<JoinHandle<()>>>,
    _instance_bridge: Mutex<Option<JoinHandle<()>>>,
    _instance: Mutex<Option<nanika_platform::SingleInstance>>,
    _diagnostics: Mutex<Option<nanika_host::Diagnostics>>,
    _hotkey_timing: Mutex<Option<nanika_platform::HotkeyTimingObserver>>
}

impl DesktopState {
    pub(crate) fn new(
        paths: nanika_storage::NanikaPaths,
        instance: nanika_platform::SingleInstance,
        diagnostics: Option<nanika_host::Diagnostics>,
        localization: LocalizationSnapshot,
        runtime_activated: bool,
        onboarding_webview_dir: Option<std::path::PathBuf>
    ) -> Result<Self, String> {
        let lifecycle = Arc::new(ShellLifecycle::default());
        let launcher = Arc::new(LauncherCoordinator::new(
            Arc::clone(&lifecycle),
            localization
        )?);
        let settings = Arc::new(SettingsCoordinator::new(
            Arc::clone(&lifecycle),
            localization
        )?);
        Ok(Self {
            _paths: paths,
            _lifecycle: lifecycle,
            _launcher: launcher,
            _settings: settings,
            _localization_reads: Arc::new(AtomicUsize::new(0)),
            _runtime_activated: Mutex::new(runtime_activated),
            _onboarding_webview_dir: Mutex::new(onboarding_webview_dir),
            _initializer: Mutex::new(None),
            _instance_bridge: Mutex::new(None),
            _instance: Mutex::new(Some(instance)),
            _diagnostics: Mutex::new(diagnostics),
            _hotkey_timing: Mutex::new(nanika_platform::HotkeyTimingObserver::install())
        })
    }

    pub(crate) fn launcher(&self) -> &LauncherCoordinator {
        &self._launcher
    }

    pub(crate) fn settings(&self) -> &SettingsCoordinator {
        &self._settings
    }

    pub(crate) fn begin_operation(
        &self,
        kind: OperationKind
    ) -> Result<OperationGuard, OperationError> {
        OperationGuard::acquire(&self._lifecycle, kind)
    }

    pub(crate) fn is_shutdown_complete(&self) -> bool {
        self._lifecycle.is_shutdown_complete()
    }

    pub(crate) fn try_begin_exit(&self) -> bool {
        self._lifecycle.try_begin_exit()
    }

    pub(crate) fn finish_exit(&self) {
        self._lifecycle.finish_exit();
    }

    pub(crate) fn wait_shutdown_complete(&self) {
        self._lifecycle.wait_shutdown_complete();
    }

    pub(crate) fn attach_dismiss(
        &self,
        dismiss: Arc<dyn Fn() -> Result<(), String> + Send + Sync>
    ) {
        self._launcher.attach_dismiss(dismiss);
    }

    pub(crate) fn set_initializer(&self, thread: JoinHandle<()>) {
        let previous = self
            ._initializer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .replace(thread);
        if let Some(previous) = previous
            && previous.join().is_err()
        {
            tracing::error!("previous initializer thread panicked");
        }
    }

    /// Initializes persistent diagnostics, tray menu, launcher WebView, and extension runtime once onboarding completes.
    pub(crate) fn activate_post_onboarding(
        &self,
        app: &tauri::AppHandle
    ) -> Result<(), OperationError> {
        let mut activated = self
            ._runtime_activated
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if *activated {
            return Ok(());
        }
        if self._lifecycle.is_shutting_down() {
            return Err(OperationError::new(Code::ApplicationShuttingDown));
        }
        {
            let mut diagnostics = self
                ._diagnostics
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if diagnostics.is_none()
                && let Ok(initialized) =
                    nanika_host::Diagnostics::initialize(self._paths.logs_root())
            {
                *diagnostics = Some(initialized);
            }
        }
        _install_tray_on_main_thread(app)?;
        crate::ensure_launcher_window(app).map_err(|error| {
            tracing::error!(%error, "could not create launcher window");
            OperationError::new(Code::SessionOpenFailed)
        })?;
        let initializer =
            crate::spawn_runtime_initializer(app, self._paths.clone()).map_err(|error| {
                tracing::error!(%error, "could not spawn runtime initializer");
                OperationError::new(Code::RuntimeStartupFailed)
            })?;
        self.set_initializer(initializer);
        *activated = true;
        Ok(())
    }

    pub(crate) fn cleanup_onboarding_webview_dir(&self) {
        let dir = self
            ._onboarding_webview_dir
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(dir) = dir {
            _remove_ephemeral_dir(&dir);
        }
    }

    pub(crate) fn cleanup_on_exit(&self, aborted_onboarding: bool) {
        self.cleanup_onboarding_webview_dir();
        if aborted_onboarding {
            #[cfg(unix)]
            {
                let _ =
                    std::fs::remove_file(self._paths.runtime_root().join("nanika.instance.lock"));
                let _ = std::fs::remove_dir(self._paths.runtime_root());
                if let Some(parent) = self._paths.runtime_root().parent() {
                    let _ = std::fs::remove_dir(parent);
                }
            }
        }
    }

    pub(crate) fn set_instance_bridge(&self, thread: JoinHandle<()>) {
        *self
            ._instance_bridge
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(thread);
    }

    pub(crate) fn preferred_window_size(&self) -> nanika_host::PreferredWindowSize {
        self._launcher.preferred_window_size()
    }

    pub(crate) fn launcher_opened(&self) {
        self._launcher.launcher_opened();
    }

    pub(crate) fn handle_composer_drop(&self, paths: Vec<std::path::PathBuf>, x: f64, y: f64) {
        self._launcher.handle_composer_drop(paths, x, y);
    }

    pub(crate) fn publish_localization(&self, localization: LocalizationSnapshot) {
        self._launcher.publish_localization(localization);
        self._settings.publish_localization(localization);
    }

    pub(crate) fn install_runtime(
        &self,
        runtime: Arc<RuntimeService>
    ) -> Result<(), OperationError> {
        if self._lifecycle.is_shutting_down() {
            return Err(OperationError::new(Code::ApplicationShuttingDown));
        }
        let lifecycle = Arc::clone(&self._lifecycle);
        let search_wakes = self._launcher.search_wake_sender();
        let invalidation_wakes = self._launcher.invalidation_wake_sender();
        let settings_wakes = self._settings.wake_sender();
        runtime.set_notifier(Arc::new(move || {
            if lifecycle.is_shutting_down() {
                return;
            }
            if matches!(
                search_wakes.try_send(SearchDelivery::Wake),
                Err(TrySendError::Disconnected(_))
            ) {
                tracing::error!("search delivery worker is closed");
            }
            if matches!(
                invalidation_wakes.try_send(ViewInvalidationDelivery::Wake),
                Err(TrySendError::Disconnected(_))
            ) {
                tracing::error!("view invalidation worker is closed");
            }
            if matches!(
                settings_wakes.try_send(SettingsDelivery::Wake),
                Err(TrySendError::Disconnected(_))
            ) {
                tracing::error!("settings delivery worker is closed");
            }
        }));
        self._launcher.install_runtime(Arc::clone(&runtime))?;
        self._settings.install_runtime(runtime);
        Ok(())
    }

    pub(crate) fn fail_startup(&self, error: OperationError) {
        self._launcher.fail_startup(error);
    }

    pub(crate) fn reserve_localization_read(
        &self
    ) -> Result<LocalizationReadPermit, OperationError> {
        LocalizationReadPermit::acquire(Arc::clone(&self._localization_reads))
    }

    pub(crate) fn read_localization_resources(
        &self,
        request: LocalizationResourceRequest
    ) -> Result<Arc<PreparedResources>, OperationError> {
        let _operation = self.begin_operation(OperationKind::ResourceRead)?;
        request.authorize_session_ids(self._settings.active_session_id(), |session_id| {
            self._launcher.authorize_session(session_id)
        })?;
        let runtime = self
            ._launcher
            .runtime()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        match request {
            LocalizationResourceRequest::Settings { scope, .. } => {
                runtime.localization_resources(&scope, None)
            }
            LocalizationResourceRequest::Launcher {
                scope, instance_id, ..
            } => runtime.localization_resources(&scope, Some(instance_id))
        }
    }

    pub(crate) fn pick_view_directory(
        &self,
        request: &ConfigurationMenuRequest,
        key: String,
        pick: impl FnOnce() -> Result<Option<String>, OperationError>,
        progress: impl Fn(SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<(), SettingsOperationError> {
        {
            let _operation = self.begin_operation(OperationKind::ConfigurationSave)?;
            let (operation_lock, runtime, extension_id) = self
                ._launcher
                .directory_configuration_authority(request, &key)?;
            let _view_operation = operation_lock
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            self._launcher
                .verify_directory_configuration_route(request, &key)?;
            SettingsCoordinator::directory_property_on(&runtime, &extension_id, &key, true, None)?;
        }
        let Some(path) = pick()? else { return Ok(()) };
        let value = serde_json::json!([path]);
        let _operation = self.begin_operation(OperationKind::ConfigurationSave)?;
        let (operation_lock, runtime, extension_id) = self
            ._launcher
            .directory_configuration_authority(request, &key)?;
        // A picker can outlive its WebView or an extension replacement.
        let _view_operation = operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let config_revision = SettingsCoordinator::directory_property_on(
            &runtime,
            &extension_id,
            &key,
            true,
            Some(&value)
        )?;
        let submit_key = key.clone();
        let (update, receipt) = self._settings.begin_configuration_save(
            &runtime,
            extension_id.clone(),
            key.clone(),
            progress,
            || {
                self._launcher
                    .verify_directory_configuration_route(request, &key)
                    .map_err(nanika_host::ConfigurationSaveError::rejected)
            },
            |_, progress_cb| {
                runtime.save_instance_configuration(
                    &extension_id,
                    request.instance_id,
                    config_revision,
                    submit_key,
                    value,
                    progress_cb
                )
            }
        )?;
        drop(_view_operation);
        self._settings.complete_settings_save(update, receipt)
    }

    pub(crate) fn invoke_configuration_menu(
        &self,
        request: &ConfigurationMenuRequest,
        operation: ConfigurationMenuOperation,
        progress: impl Fn(SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<(), SettingsOperationError> {
        let kind = match operation {
            ConfigurationMenuOperation::Set { .. } => OperationKind::ConfigurationSave,
            _ => OperationKind::ConfigurationAction
        };
        let _operation = self.begin_operation(kind)?;
        let (runtime, extension_id) = self._launcher.configuration_menu_authority(request)?;
        match operation {
            ConfigurationMenuOperation::PickDirectory { .. } => {
                Err(OperationError::new(Code::ActionUnavailable).into())
            }
            ConfigurationMenuOperation::Action { id, confirmed } => runtime
                .invoke_configuration_menu_action(
                    &extension_id,
                    request.instance_id,
                    &id,
                    if confirmed {
                        nanika_protocol::ActionInvocation::Confirmed
                    } else {
                        nanika_protocol::ActionInvocation::Explicit
                    }
                )
                .map_err(Into::into),
            ConfigurationMenuOperation::Set {
                key,
                value,
                revision
            } => {
                let (update, receipt) = self._settings.begin_configuration_save(
                    &runtime,
                    extension_id.clone(),
                    key.clone(),
                    progress,
                    || Ok(()),
                    |_, progress_cb| {
                        runtime.save_menu_configuration(
                            &extension_id,
                            request.instance_id,
                            revision,
                            key,
                            value,
                            progress_cb
                        )
                    }
                )?;
                self._settings.complete_settings_save(update, receipt)
            }
        }
    }

    pub(crate) fn prepare_quit(&self, confirm: impl FnOnce() -> bool) -> bool {
        self._lifecycle
            .prepare_quit(|| self.has_background_work(), confirm)
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self._launcher.has_background_work()
    }

    pub(crate) fn shutdown(&self) -> bool {
        self.shutdown_with(|| {})
    }

    pub(crate) fn shutdown_with(&self, cleanup: impl FnOnce()) -> bool {
        self._lifecycle.run_shutdown(|| {
            let initializer = self
                ._initializer
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            if let Some(thread) = initializer
                && thread.join().is_err()
            {
                tracing::error!("runtime initializer panicked");
            }
            let runtime = self._launcher.runtime();
            // Wake blocked protocol receivers before waiting for workers or shutting down extensions.
            if let Some(runtime) = &runtime {
                runtime.request_shutdown();
            }
            self._launcher.shutdown();
            self._settings.shutdown();
            if let Some(runtime) = runtime {
                runtime.shutdown();
            }
            let instance = self
                ._instance
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            drop(instance);
            let instance_bridge = self
                ._instance_bridge
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            if let Some(thread) = instance_bridge
                && thread.join().is_err()
            {
                tracing::error!("instance bridge panicked");
            }
            let hotkey_timing = self
                ._hotkey_timing
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            drop(hotkey_timing);
            let diagnostics = self
                ._diagnostics
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            drop(diagnostics);
            cleanup();
        })
    }
}

impl Drop for DesktopState {
    fn drop(&mut self) {
        let _ = self.shutdown();
        self.cleanup_onboarding_webview_dir();
    }
}

fn _install_tray_on_main_thread(app: &tauri::AppHandle) -> Result<(), OperationError> {
    if app.tray_by_id("nanika").is_some() {
        return Ok(());
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = crate::install_tray_and_localization(&handle);
        let _ = sender.send(result);
    })
    .map_err(|error| {
        tracing::error!(%error, "could not dispatch tray installation to main thread");
        OperationError::new(Code::SessionOpenFailed)
    })?;
    receiver
        .recv()
        .map_err(|error| {
            tracing::error!(%error, "tray installation channel closed");
            OperationError::new(Code::SessionOpenFailed)
        })?
        .map_err(|error| {
            tracing::error!(%error, "tray installation failed");
            OperationError::new(Code::SessionOpenFailed)
        })
}

fn _remove_ephemeral_dir(dir: &std::path::Path) {
    // WebView2 helper processes on Windows release file handles asynchronously after window close.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if !dir.exists() || std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
