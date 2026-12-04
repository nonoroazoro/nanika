use nanika_host::{OperationError, OperationErrorCode as Code};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};
use std::thread::JoinHandle;

use crate::{
    ApplicationSnapshot, DesktopRuntime, InvokeCandidateRequest, PublishQueryRequest,
    RootSearchSnapshot, SearchDelivery, SearchSession, ViewInvalidationDelivery
};

pub(crate) struct DesktopState {
    _shell: std::sync::OnceLock<tauri::AppHandle>,
    _localization_reads: Arc<AtomicUsize>,
    _language_refresh: Mutex<Option<crate::language_refresh::LanguageRefresh>>,
    _launcher_refresh: Mutex<Option<crate::launcher_refresh::LauncherRefresh>>,
    next_session_id: AtomicU64,
    next_settings_request: AtomicU64,
    settings_operation_lock: Mutex<()>,
    settings_applications: Arc<Mutex<crate::SettingsApplications>>,
    stopping: AtomicBool,
    _quit_approved: AtomicBool,
    operations: RwLock<()>,
    initializer: Mutex<Option<JoinHandle<()>>>,
    instance_bridge: Mutex<Option<JoinHandle<()>>>,
    shared: Arc<Mutex<DesktopRuntime>>,
    wakes: SyncSender<SearchDelivery>,
    dispatcher: Mutex<Option<JoinHandle<()>>>,
    view_invalidation_wakes: SyncSender<ViewInvalidationDelivery>,
    view_invalidation_dispatcher: Mutex<Option<JoinHandle<()>>>,
    instance: Mutex<Option<nanika_platform::SingleInstance>>,
    diagnostics: Mutex<Option<nanika_host::Diagnostics>>,
    hotkey_timing: Mutex<Option<nanika_platform::HotkeyTimingObserver>>
}

impl DesktopState {
    /// The current live extension requests a preset; the shell owns actual native geometry.
    pub(crate) fn preferred_window_size(&self) -> nanika_host::PreferredWindowSize {
        let state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state
            .session
            .as_ref()
            .map(|session| {
                let extensions = state
                    .runtime
                    .as_ref()
                    .map(|runtime| runtime.extension_info())
                    .unwrap_or_default();
                session.navigation.preferred_window_size(&extensions)
            })
            .unwrap_or_default()
    }

    pub(crate) fn verify_composer_file_pick(
        &self,
        request: &crate::PickComposerFilesRequest
    ) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        let state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.authorize(request.session_id)?;
        session
            .navigation
            .authorize_conversation_route(request.route_id, &request.binding)
    }

    pub(crate) fn authorize_composer_files(
        &self,
        request: &crate::PickComposerFilesRequest,
        parts: &[nanika_protocol::ConversationPromptPart]
    ) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_mut()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.authorize(request.session_id)?;
        session
            .navigation
            .authorize_attachments(request.route_id, &request.binding, parts)
    }

    pub(crate) fn handle_composer_drop(&self, paths: Vec<std::path::PathBuf>, x: f64, y: f64) {
        let target = {
            let Ok(_operation) = self.begin_operation() else {
                return;
            };
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(session) = state.session.as_ref() else {
                return;
            };
            let Some((route_id, binding)) = session.navigation.current_conversation_target() else {
                return;
            };
            (session.id, route_id, binding)
        };
        let validated = crate::commands::validate_composer_files(paths);
        let Ok(_operation) = self.begin_operation() else {
            return;
        };
        let (channel, event) = {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(session) = state
                .session
                .as_mut()
                .filter(|session| session.id == target.0)
            else {
                return;
            };
            if session
                .navigation
                .authorize_conversation_route(target.1, &target.2)
                .is_err()
            {
                return;
            }
            let event = match validated {
                Ok(files) => {
                    if session
                        .navigation
                        .authorize_attachments(target.1, &target.2, &files)
                        .is_err()
                    {
                        return;
                    }
                    crate::ComposerDropEvent::Files {
                        route_id: target.1,
                        binding: target.2,
                        x,
                        y,
                        files
                    }
                }
                Err(message) => crate::ComposerDropEvent::Error {
                    route_id: target.1,
                    binding: target.2,
                    x,
                    y,
                    message
                }
            };
            (session.composer_drops.clone(), event)
        };
        let _ = channel.send(event);
    }

    pub(crate) fn menu_actions(
        &self,
        request: &crate::ContextMenuRequest
    ) -> Result<Vec<nanika_protocol::Action>, OperationError> {
        let state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.menu_actions(request)
    }

    pub(crate) fn invoke_menu_action(
        &self,
        request: &crate::ContextMenuRequest,
        action_id: String,
        confirmed: bool
    ) -> Result<Option<crate::ViewEventReceipt>, OperationError> {
        let invocation = if confirmed {
            nanika_protocol::ActionInvocation::Confirmed
        } else {
            nanika_protocol::ActionInvocation::Explicit
        };
        let actions = self.menu_actions(request)?;
        if !actions
            .iter()
            .any(|action| action.id == action_id && action.allows_invocation(invocation))
        {
            return Err(OperationError::new(Code::ActionUnavailable));
        }
        match &request.target {
            crate::MenuTarget::Search {
                request_id,
                extension_id,
                entry_id,
                result_revision
            } => self
                .run_invocation(&InvokeCandidateRequest {
                    session_id: request.session_id,
                    request_id: *request_id,
                    result_revision: *result_revision,
                    extension_id: extension_id.clone(),
                    entry_id: entry_id.clone(),
                    action_id,
                    invocation
                })
                .map(|()| None),
            crate::MenuTarget::View {
                route_id,
                revision,
                item_id
            } => self
                .run_view_event(
                    crate::ViewEventRequest {
                        session_id: request.session_id,
                        route_id: *route_id,
                        revision: *revision,
                        operation: crate::ViewOperation::Event {
                            event: nanika_protocol::ViewEvent::ActionInvoked {
                                invocation,
                                item_id: item_id.clone(),
                                action_id
                            }
                        }
                    },
                    Some(*revision)
                )
                .map(Some)
        }
    }

    pub(crate) fn configuration_menu(
        &self,
        request: &crate::ConfigurationMenuRequest
    ) -> Result<nanika_host::ConfigurationMenu, OperationError> {
        let (runtime, extension_id) = self._configuration_menu_authority(request)?;
        runtime.configuration_menu(&extension_id, request.instance_id)
    }

    pub(crate) fn pick_view_directory(
        &self,
        request: &crate::ConfigurationMenuRequest,
        key: String,
        pick: impl FnOnce() -> Result<Option<String>, OperationError>,
        progress: impl Fn(crate::SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<(), crate::SettingsOperationError> {
        {
            let _operation = self
                .begin_operation()
                .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
            let operation_lock = {
                let state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let session = state
                    .session
                    .as_ref()
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
                session.directory_configuration_route(request, &key)?;
                Arc::clone(&session.view_operation_lock)
            };
            let _view_operation = operation_lock
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            {
                let state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let session = state
                    .session
                    .as_ref()
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
                session.directory_configuration_route(request, &key)?;
            }
            let (runtime, extension_id) = self._configuration_menu_authority(request)?;
            let configuration = runtime
                .extension_configurations()
                .into_iter()
                .find(|configuration| configuration.extension_id == extension_id)
                .ok_or_else(|| OperationError::new(Code::DirectorySettingUnavailable))?;
            configuration
                .contribution
                .properties
                .get(&key)
                .map(|property| &property.schema)
                .filter(|schema| schema.is_directory_list() && schema.max_items == Some(1))
                .ok_or_else(|| OperationError::new(Code::DirectorySettingUnavailable))?;
        }
        let Some(path) = pick()? else { return Ok(()) };
        let value = serde_json::json!([path]);
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        let operation_lock = {
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let session = state
                .session
                .as_ref()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.directory_configuration_route(request, &key)?;
            Arc::clone(&session.view_operation_lock)
        };
        // A picker can outlive its WebView or an extension replacement.
        let _view_operation = operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (runtime, extension_id) = self._configuration_menu_authority(request)?;
        let configuration = runtime
            .extension_configurations()
            .into_iter()
            .find(|configuration| configuration.extension_id == extension_id)
            .ok_or_else(|| OperationError::new(Code::DirectorySettingUnavailable))?;
        let schema = configuration
            .contribution
            .properties
            .get(&key)
            .map(|property| &property.schema)
            .filter(|schema| schema.is_directory_list() && schema.max_items == Some(1))
            .ok_or_else(|| OperationError::new(Code::DirectorySettingUnavailable))?;
        schema
            .validate_value(&value)
            .map_err(|detail| OperationError::with_detail(Code::DirectoryPathInvalid, detail))?;
        let (update, receipt) = {
            let _settings = self
                .settings_operation_lock
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let session = state
                .session
                .as_ref()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.directory_configuration_route(request, &key)?;
            drop(state);
            let id = self.next_settings_request.fetch_add(1, Ordering::Relaxed);
            let update = crate::SettingsApplicationUpdate {
                request_id: id,
                extension_id: extension_id.clone(),
                resource_scope: runtime.localization_scope(&extension_id),
                key: key.clone(),
                result: crate::SettingsSaveResult::Running { progress: None }
            };
            let pending = update.clone();
            let receipt = runtime.save_instance_configuration(
                &extension_id,
                request.instance_id,
                configuration.revision,
                key,
                value,
                Arc::new(move |value| {
                    let mut update = pending.clone();
                    update.result = crate::SettingsSaveResult::Running {
                        progress: Some(value)
                    };
                    progress(update);
                })
            )?;
            self.publish_settings_application(update.clone());
            (update, receipt)
        };
        self.complete_settings_save(update, receipt)
    }

    pub(crate) fn invoke_configuration_menu(
        &self,
        request: &crate::ConfigurationMenuRequest,
        operation: crate::ConfigurationMenuOperation,
        progress: impl Fn(crate::SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<(), crate::SettingsOperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        let (runtime, extension_id) = self._configuration_menu_authority(request)?;
        match operation {
            crate::ConfigurationMenuOperation::PickDirectory { .. } => {
                Err(OperationError::new(Code::ActionUnavailable).into())
            }
            crate::ConfigurationMenuOperation::Action { id, confirmed } => runtime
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
            crate::ConfigurationMenuOperation::Set {
                key,
                value,
                revision
            } => {
                let (update, receipt) = {
                    let _settings = self
                        .settings_operation_lock
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    let id = self.next_settings_request.fetch_add(1, Ordering::Relaxed);
                    let update = crate::SettingsApplicationUpdate {
                        request_id: id,
                        extension_id: extension_id.clone(),
                        resource_scope: runtime.localization_scope(&extension_id),
                        key: key.clone(),
                        result: crate::SettingsSaveResult::Running { progress: None }
                    };
                    let pending = update.clone();
                    let receipt = runtime.save_menu_configuration(
                        &extension_id,
                        request.instance_id,
                        revision,
                        key,
                        value,
                        Arc::new(move |value| {
                            let mut update = pending.clone();
                            update.result = crate::SettingsSaveResult::Running {
                                progress: Some(value)
                            };
                            progress(update);
                        })
                    )?;
                    self.publish_settings_application(update.clone());
                    (update, receipt)
                };
                self.complete_settings_save(update, receipt)
            }
        }
    }

    pub(crate) fn complete_settings_save(
        &self,
        mut update: crate::SettingsApplicationUpdate,
        receipt: nanika_host::ConfigurationSaveReceipt
    ) -> Result<(), crate::SettingsOperationError> {
        let result = receipt.wait();
        let error = match &result {
            Ok(outcome) => outcome
                .error
                .clone()
                .map(crate::SettingsOperationError::Configuration),
            Err(error) => Some(crate::SettingsOperationError::Configuration(
                nanika_host::ConfigurationSaveError::unconfirmed(error.clone())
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
        self.publish_settings_application(update);
        error.map_or(Ok(()), Err)
    }

    pub(crate) fn new(
        instance: nanika_platform::SingleInstance,
        diagnostics: nanika_host::Diagnostics,
        localization: nanika_localization::LocalizationSnapshot
    ) -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(DesktopRuntime {
            localization,
            ..Default::default()
        }));
        let refresh_state = Arc::clone(&shared);
        let launcher_refresh = crate::launcher_refresh::LauncherRefresh::spawn(move || {
            let (runtime, generation) = {
                let state = refresh_state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let Some(runtime) = &state.runtime else {
                    // Extension initialization scans the latest configured paths.
                    return;
                };
                (
                    Arc::clone(runtime),
                    state
                        .session
                        .as_ref()
                        .map_or(1, |session| session.generation.max(1))
                )
            };
            // Neither the native event loop nor the Channel writer waits for discovery.
            // CandidatesChanged schedules each contributor's current query through
            // the existing instance-bound delivery path, including during navigation.
            if let Err(errors) = runtime.refresh_root_search(generation) {
                for warning in errors {
                    tracing::warn!(extension_id = warning.extension_id, error = %warning.error, "launcher catalog refresh failed");
                }
            }
        })
        .map_err(|error| error.to_string())?;
        let (wakes, receiver) = mpsc::sync_channel(1);
        let worker_state = Arc::clone(&shared);
        let settings_applications = Arc::new(Mutex::new({
            let mut settings = crate::SettingsApplications::default();
            settings.localization = localization;
            settings
        }));
        let delivery_settings = Arc::clone(&settings_applications);
        let dispatcher = std::thread::Builder::new()
            .name("nanika-search-delivery".to_owned())
            .spawn(move || {
                crate::search_delivery::run_delivery(&worker_state, receiver, &delivery_settings)
            })
            .map_err(|error| error.to_string())?;
        let (view_invalidation_wakes, view_invalidation_receiver) = mpsc::sync_channel(1);
        let invalidation_state = Arc::clone(&shared);
        let invalidation_search_wakes = wakes.clone();
        let view_invalidation_dispatcher = std::thread::Builder::new()
            .name("nanika-view-invalidation".to_owned())
            .spawn(move || {
                crate::view_invalidation_delivery::run_delivery(
                    &invalidation_state,
                    view_invalidation_receiver,
                    &invalidation_search_wakes
                )
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            _shell: std::sync::OnceLock::new(),
            _localization_reads: Arc::new(AtomicUsize::new(0)),
            _language_refresh: Mutex::new(None),
            _launcher_refresh: Mutex::new(Some(launcher_refresh)),
            next_session_id: AtomicU64::new(1),
            next_settings_request: AtomicU64::new(1),
            settings_operation_lock: Mutex::new(()),
            settings_applications,
            stopping: AtomicBool::new(false),
            _quit_approved: AtomicBool::new(false),
            operations: RwLock::new(()),
            initializer: Mutex::new(None),
            instance_bridge: Mutex::new(None),
            shared,
            wakes,
            dispatcher: Mutex::new(Some(dispatcher)),
            view_invalidation_wakes,
            view_invalidation_dispatcher: Mutex::new(Some(view_invalidation_dispatcher)),
            instance: Mutex::new(Some(instance)),
            diagnostics: Mutex::new(Some(diagnostics)),
            hotkey_timing: Mutex::new(nanika_platform::HotkeyTimingObserver::install())
        })
    }

    pub(crate) fn attach_shell(&self, app: tauri::AppHandle) {
        self._shell
            .set(app)
            .expect("desktop shell is attached once");
    }

    pub(crate) fn set_language_refresh(&self, refresh: crate::language_refresh::LanguageRefresh) {
        *self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(refresh);
    }

    pub(crate) fn refresh_language(&self) {
        if let Some(refresh) = self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            refresh.wake();
        }
    }

    pub(crate) fn launcher_opened(&self) {
        if self.stopping.load(Ordering::Acquire) || self._quit_approved.load(Ordering::Acquire) {
            return;
        }
        if let Some(refresh) = self
            ._launcher_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            refresh.wake();
        }
    }

    pub(crate) fn open_session(
        &self,
        updates: tauri::ipc::Channel<RootSearchSnapshot>,
        composer_drops: tauri::ipc::Channel<crate::ComposerDropEvent>
    ) -> Result<ApplicationSnapshot, OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        let id = self.next_session_id.fetch_add(1, Ordering::Relaxed);
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut session = SearchSession::new(id, updates, composer_drops);
        if let Some(runtime) = &state.runtime {
            session.generation = runtime
                .begin_query("")
                .map_err(|detail| OperationError::with_detail(Code::SessionOpenFailed, detail))?;
        }
        // Registration and the initial empty query are atomic relative to delivery.
        // The response contains metadata only; all search data uses the Channel.
        let previous = state.session.replace(session);
        let runtime = state.runtime.clone();
        let localization = state.localization;
        drop(state);
        self.wake();
        retire_views(runtime, previous);
        tracing::debug!(session_id = id, "frontend session opened");
        Ok(ApplicationSnapshot {
            session_id: id,
            version: env!("CARGO_PKG_VERSION"),
            localization,
            platform: nanika_platform::target_platform(),
            max_query_chars: nanika_search::MAX_QUERY_CHARS,
            resource_origin: crate::resource_protocol::origin().to_owned()
        })
    }

    pub(crate) fn publish_query(&self, request: PublishQueryRequest) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        request.validate()?;
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let DesktopRuntime {
            runtime, session, ..
        } = &mut *state;
        let session = session
            .as_mut()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.authorize(request.session_id)?;
        if request.request_id <= session.request_id {
            // Async commands may reach Rust in a different order from user input.
            return Ok(());
        }
        session.request_id = request.request_id;
        session.query = request.query;
        session.navigation.clear_error();
        session.delivered = None;
        session.result_range.0 = 0;
        session.delivered_range = None;
        session.phase = None;
        session.generation = if let Some(runtime) = runtime {
            runtime
                .begin_query(session.query.clone())
                .map_err(|detail| {
                    OperationError::with_detail(Code::SearchSubmissionFailed, detail)
                })?
        } else {
            0
        };
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn read_results(
        &self,
        request: crate::ReadResultsRequest
    ) -> Result<(), OperationError> {
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_mut()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.request_range(request)?;
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn acknowledge_search(
        &self,
        session_id: u64,
        revision: u64
    ) -> Result<(), OperationError> {
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_mut()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.authorize(session_id)?;
        if session.in_flight.is_some_and(|(sent, _)| sent == revision) {
            let elapsed = session
                .in_flight
                .take()
                .map(|(_, at)| at.elapsed().as_millis());
            tracing::debug!(session_id, revision, elapsed_ms = ?elapsed, "frontend received search update");
        } else {
            return Err(OperationError::new(Code::SearchAcknowledgementFailed));
        }
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn close_session(&self, session_id: u64) {
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let previous = if state
            .session
            .as_ref()
            .is_some_and(|session| session.id == session_id)
        {
            state.session.take()
        } else {
            None
        };
        let runtime = state.runtime.clone();
        drop(state);
        retire_views(runtime, previous);
        self.wake();
    }

    pub(crate) fn run_invocation(
        &self,
        request: &InvokeCandidateRequest
    ) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        let (runtime, query, snapshot) = {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let runtime = Arc::clone(
                state
                    .runtime
                    .as_ref()
                    .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?
            );
            let session = state
                .session
                .as_mut()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.authorize(request.session_id)?;
            session.authorize_result(request.request_id, request.result_revision)?;
            if !session.navigation.stack.is_empty() {
                return Err(OperationError::new(Code::SearchChanged));
            }
            let snapshot = session
                .delivered
                .clone()
                .filter(|snapshot| snapshot.generation == session.generation)
                .ok_or_else(|| {
                    OperationError::with_detail(
                        Code::SearchChanged,
                        "Search results are not ready."
                    )
                })?;
            session
                .navigation
                .begin()
                .map_err(|detail| OperationError::with_detail(Code::OperationPending, detail))?;
            (runtime, session.query.clone(), snapshot)
        };
        self.wake();
        let generation = snapshot.generation;
        let result = (|| {
            let completion = runtime.invoke_with_usage(
                &snapshot,
                &request.extension_id,
                &request.entry_id,
                &request.action_id,
                &query,
                request.invocation
            )?;
            let instance_id = completion.instance_id;
            apply_invocation_completion(completion, |effect| {
                self._apply_navigation(
                    request.session_id,
                    &runtime,
                    (&request.extension_id, instance_id),
                    generation,
                    effect,
                    false
                )
            })
        })();
        let _ = self.finish_navigation(request.session_id, result.clone());
        result
    }

    /// Read-only source access does not acquire the navigation operation mutex or
    /// create navigation revisions. Authority is checked again before delivery.
    pub(crate) fn read_text(
        &self,
        request: crate::ReadTextRequest
    ) -> Result<nanika_protocol::SourceChunk, nanika_host::OperationError> {
        use nanika_host::{OperationError, OperationErrorCode as Code};
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        let (runtime, route) = {
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let session = state
                .session
                .as_ref()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.authorize(request.session_id)?;
            let route = session
                .navigation
                .authorize_text_read(&request)
                .map_err(|detail| OperationError::with_detail(Code::TextSourceChanged, detail))?
                .clone();
            (
                Arc::clone(
                    state
                        .runtime
                        .as_ref()
                        .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?
                ),
                route
            )
        };
        let receiver = runtime.read_text(
            &route.extension_id,
            route.instance_id,
            route.generation,
            route.view_id,
            request.read.clone()
        )?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let result = receiver.recv_timeout(std::time::Duration::from_millis(50));
            {
                let state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let session = state
                    .session
                    .as_ref()
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
                session.authorize(request.session_id)?;
                session
                    .navigation
                    .authorize_text_revision(route.route_id, route.revision)
                    .map_err(|detail| {
                        OperationError::with_detail(Code::TextSourceChanged, detail)
                    })?;
                let current =
                    session
                        .navigation
                        .authorize_text_read(&request)
                        .map_err(|detail| {
                            OperationError::with_detail(Code::TextSourceChanged, detail)
                        })?;
                if current.instance_id != route.instance_id
                    || current.generation != route.generation
                {
                    return Err(OperationError::new(Code::TextSourceChanged));
                }
            }
            match result {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(OperationError::new(Code::ExtensionUnavailable));
                }
                Err(mpsc::RecvTimeoutError::Timeout) if std::time::Instant::now() >= deadline => {
                    return Err(OperationError::new(Code::TextReadTimeout));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    pub(crate) fn run_view_event(
        &self,
        request: crate::ViewEventRequest,
        menu_revision: Option<u64>
    ) -> Result<crate::ViewEventReceipt, OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        // A retired WebView must not hold up an unrelated session's operations.
        let operation_lock = {
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let session = state
                .session
                .as_ref()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.authorize(request.session_id)?;
            Arc::clone(&session.view_operation_lock)
        };
        let _operation_guard = operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (runtime, route) = {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let runtime = Arc::clone(
                state
                    .runtime
                    .as_ref()
                    .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?
            );
            let session = state
                .session
                .as_mut()
                .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
            session.authorize(request.session_id)?;
            // Exclude invalidation while validating the route passed to the extension.
            let route = session
                .navigation
                .authorize_input(&request, menu_revision)?
                .clone();
            session.navigation.admit_input(&request)?;
            session
                .navigation
                .begin()
                .map_err(|detail| OperationError::with_detail(Code::OperationPending, detail))?;
            (runtime, route)
        };
        self.wake();
        let closing = matches!(request.operation, crate::ViewOperation::Back);
        let result = (|| {
            let completion = if let crate::ViewOperation::Event { event } = request.operation {
                runtime.view_event(
                    &route.extension_id,
                    route.instance_id,
                    route.generation,
                    &route.view_id,
                    route.revision,
                    event
                )?
            } else {
                runtime.close_view(
                    &route.extension_id,
                    route.instance_id,
                    route.generation,
                    &route.view_id,
                    route.revision
                )?
            };
            let completion = completion.recv().map_err(|_| {
                OperationError::with_detail(
                    Code::ViewOperationUnconfirmed,
                    "Extension closed without a view result."
                )
            })??;
            if let Some(view) = completion.view {
                let mut state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let session = state
                    .session
                    .as_mut()
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
                session.authorize(request.session_id)?;
                session
                    .navigation
                    .authorize_view(route.route_id, route.revision)
                    .map_err(|detail| OperationError::with_detail(Code::ViewChanged, detail))?;
                runtime.with_extension_instance(&route.extension_id, route.instance_id, || {
                    session
                        .navigation
                        .replace_view(route.route_id, completion.revision, view);
                });
            }
            self._apply_navigation(
                request.session_id,
                &runtime,
                (&route.extension_id, route.instance_id),
                route.generation,
                completion.effect,
                closing
            )?;
            Ok(completion.revision)
        })();
        let navigation_revision = self.finish_navigation(
            request.session_id,
            result.as_ref().map(|_| ()).map_err(Clone::clone)
        );
        result.and_then(|view_revision| {
            Ok(crate::ViewEventReceipt {
                view_revision,
                navigation_revision: navigation_revision
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?
            })
        })
    }

    fn _configuration_menu_authority(
        &self,
        request: &crate::ConfigurationMenuRequest
    ) -> Result<(Arc<nanika_host::RuntimeService>, String), OperationError> {
        let state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        let route = session.configuration_menu_route(request)?;
        let runtime = state
            .runtime
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        Ok((runtime, route.extension_id.clone()))
    }

    fn _apply_navigation(
        &self,
        session_id: u64,
        runtime: &nanika_host::RuntimeService,
        origin: (&str, u64),
        generation: u64,
        effect: nanika_protocol::NavigationEffect,
        already_closed: bool
    ) -> Result<(), OperationError> {
        let dismiss = matches!(effect, nanika_protocol::NavigationEffect::Dismiss);
        let (extension_id, instance_id) = origin;
        if runtime.instance_id(extension_id) != Some(instance_id) {
            return Ok(());
        }
        let (routes, restore_parent) = {
            let state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let session = state
                .session
                .as_ref()
                .filter(|session| session.id == session_id);
            if let Some(session) = session {
                match &effect {
                    nanika_protocol::NavigationEffect::Pop => (
                        if already_closed {
                            Vec::new()
                        } else {
                            session
                                .navigation
                                .stack
                                .last()
                                .cloned()
                                .into_iter()
                                .collect()
                        },
                        true
                    ),
                    nanika_protocol::NavigationEffect::Promote { view_id } => {
                        if let Some(target) = session.navigation.stack.iter().find(|route| {
                            route.extension_id == extension_id
                                && route.instance_id == instance_id
                                && route.generation == generation
                                && route.view_id == *view_id
                        }) {
                            let top_changed = session
                                .navigation
                                .stack
                                .last()
                                .is_some_and(|top| top.route_id != target.route_id);
                            let closing = session
                                .navigation
                                .stack
                                .iter()
                                .rev()
                                .filter(|route| {
                                    route.extension_id == extension_id
                                        && route.instance_id == instance_id
                                        && route.route_id != target.route_id
                                })
                                .cloned()
                                .collect();
                            (closing, top_changed)
                        } else {
                            (Vec::new(), false)
                        }
                    }
                    _ => (Vec::new(), false)
                }
            } else {
                drop(state);
                // If the action outlives its WebView, release its new view instead of crossing sessions.
                if let nanika_protocol::NavigationEffect::Push {
                    view_id, revision, ..
                } = effect
                {
                    close_runtime_view(
                        runtime,
                        extension_id,
                        instance_id,
                        generation,
                        &view_id,
                        revision
                    )?;
                }
                return Ok(());
            }
        };
        let mut closed_route_ids = Vec::new();
        for route in routes {
            if let Err(error) = close_runtime_view(
                runtime,
                &route.extension_id,
                route.instance_id,
                route.generation,
                &route.view_id,
                route.revision
            ) {
                if !closed_route_ids.is_empty() {
                    let mut state = self
                        .shared
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    if let Some(session) = state
                        .session
                        .as_mut()
                        .filter(|session| session.id == session_id)
                    {
                        session.navigation.retain_live_routes(|route| {
                            !closed_route_ids.contains(&route.route_id)
                        });
                    }
                }
                return Err(error);
            }
            closed_route_ids.push(route.route_id);
        }
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // Release only new views; duplicate IDs still belong to existing routes.
        let cleanup =
            match &effect {
                nanika_protocol::NavigationEffect::Push {
                    view_id, revision, ..
                } if !state.session.as_ref().is_some_and(|session| {
                    session.navigation.stack.iter().any(|route| {
                        route.extension_id == extension_id && route.view_id == *view_id
                    })
                }) =>
                {
                    Some((view_id.clone(), *revision))
                }
                _ => None
            };
        let retired = state
            .session
            .as_ref()
            .is_none_or(|session| session.id != session_id);
        let Some(info) = runtime
            .extension_info()
            .into_iter()
            .find(|info| info.id == extension_id)
        else {
            if !closed_route_ids.is_empty()
                && let Some(session) = state
                    .session
                    .as_mut()
                    .filter(|session| session.id == session_id)
            {
                session
                    .navigation
                    .retain_live_routes(|route| !closed_route_ids.contains(&route.route_id));
            }
            return Err(OperationError::new(Code::ExtensionUnavailable));
        };
        let mut applied = false;
        let result = if let Some(session) = state
            .session
            .as_mut()
            .filter(|session| session.id == session_id)
        {
            let outcome = runtime
                .with_extension_instance(extension_id, instance_id, || {
                    applied = true;
                    session
                        .navigation
                        .apply(&info, instance_id, generation, effect)
                })
                .unwrap_or(Ok(()));
            if outcome.is_err() && !closed_route_ids.is_empty() {
                session
                    .navigation
                    .retain_live_routes(|route| !closed_route_ids.contains(&route.route_id));
            }
            outcome
        } else {
            Ok(())
        };
        drop(state);
        if (retired || result.is_err())
            && let Some((view_id, revision)) = cleanup
        {
            close_runtime_view(
                runtime,
                extension_id,
                instance_id,
                generation,
                &view_id,
                revision
            )
            .map_err(|cleanup| OperationError::Cleanup {
                primary: Box::new(
                    result
                        .as_ref()
                        .err()
                        .cloned()
                        .unwrap_or_else(|| OperationError::new(Code::SessionUnavailable))
                ),
                cleanup: Box::new(cleanup)
            })?;
        }
        result?;
        if dismiss && applied {
            // Native handoff must not wait for a hidden WebView to consume a snapshot.
            if let Some(app) = self._shell.get() {
                crate::window::request_launcher_visibility(
                    app,
                    crate::LauncherVisibilityAction::Dismiss
                )
                .map_err(|detail| OperationError::with_detail(Code::WindowCloseFailed, detail))?;
            }
        }
        if restore_parent {
            // Covered routes may have revoked text and stale controls. Renew the
            // exposed parent through its owner before completing navigation.
            let parent = {
                let state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                state
                    .session
                    .as_ref()
                    .filter(|session| session.id == session_id)
                    .and_then(|session| {
                        let route = session.navigation.stack.last()?;
                        let revocation_seq = session.navigation.text_revocation_seq(route.route_id);
                        Some((route.clone(), revocation_seq))
                    })
            };
            if let Some((parent, revocation_seq)) = parent {
                let refreshed = crate::view_invalidation_delivery::refresh_route(
                    &self.shared,
                    runtime,
                    &parent
                );
                let mut state = self
                    .shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                runtime.with_extension_instance(&parent.extension_id, parent.instance_id, || {
                    match refreshed {
                        Ok(completion) => crate::view_invalidation_delivery::apply_completion(
                            &mut state,
                            session_id,
                            &parent,
                            completion.revision,
                            completion.view,
                            revocation_seq
                        ),
                        Err(error) => crate::view_invalidation_delivery::apply_failure(
                            &mut state, session_id, &parent, error
                        )
                    }
                });
            }
        }
        Ok(())
    }

    fn finish_navigation(
        &self,
        session_id: u64,
        result: Result<(), OperationError>
    ) -> Option<u64> {
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let revision = state
            .session
            .as_mut()
            .filter(|session| session.id == session_id)
            .map(|session| {
                session.navigation.finish(result);
                session.navigation.revision
            });
        drop(state);
        self.wake();
        revision
    }

    pub(crate) fn install_runtime(
        &self,
        runtime: Arc<nanika_host::RuntimeService>
    ) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        let wakes = self.wakes.clone();
        let view_invalidation_wakes = self.view_invalidation_wakes.clone();
        runtime.set_notifier(Arc::new(move || {
            // A full wake slot already guarantees the latest state will be read.
            if matches!(
                wakes.try_send(SearchDelivery::Wake),
                Err(TrySendError::Disconnected(_))
            ) {
                tracing::error!("search delivery worker is closed");
            }
            if matches!(
                view_invalidation_wakes.try_send(ViewInvalidationDelivery::Wake),
                Err(TrySendError::Disconnected(_))
            ) {
                tracing::error!("view invalidation worker is closed");
            }
        }));
        let mut state = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(session) = &mut state.session {
            session.generation = runtime
                .begin_query(session.query.clone())
                .map_err(|detail| OperationError::with_detail(Code::SearchUnavailable, detail))?;
        }
        state.runtime = Some(runtime);
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn startup_diagnostic(
        &self,
        session_id: u64
    ) -> Result<nanika_host::LifecycleFailure, OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        self.shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .startup_diagnostic(session_id)
    }

    pub(crate) fn fail_startup(&self, error: OperationError) {
        tracing::error!(%error, "runtime initialization failed");
        self.shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .fail_startup(error);
        self.wake();
    }

    fn wake(&self) {
        if matches!(
            self.wakes.try_send(SearchDelivery::Wake),
            Err(TrySendError::Disconnected(_))
        ) {
            tracing::error!("search delivery worker is closed");
        }
    }

    pub(crate) fn set_initializer(&self, thread: JoinHandle<()>) {
        *self
            .initializer
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(thread);
    }

    pub(crate) fn set_instance_bridge(&self, thread: JoinHandle<()>) {
        *self
            .instance_bridge
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(thread);
    }

    pub(crate) fn begin_operation(&self) -> Result<RwLockReadGuard<'_, ()>, String> {
        // Some callers run on the UI executor. Never block them behind a native
        // quit dialog or process cleanup that itself needs the event loop to run.
        let guard = match self.operations.try_read() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(
                    "A lifecycle operation is in progress. Try again after it finishes.".into()
                );
            }
        };
        if self.stopping.load(Ordering::Acquire) || self._quit_approved.load(Ordering::Acquire) {
            return Err("Nanika is shutting down.".to_owned());
        }
        Ok(guard)
    }

    pub(crate) fn publish_localization(
        &self,
        localization: nanika_localization::LocalizationSnapshot
    ) {
        {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if localization.revision <= state.localization.revision {
                return;
            }
            state.localization = localization;
        }
        self.settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .localization = localization;
        self.wake();
    }

    pub(crate) fn subscribe_settings(&self, updates: tauri::ipc::Channel<crate::SettingsEvent>) {
        self.settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .subscribe(
                self.next_session_id.fetch_add(1, Ordering::Relaxed),
                updates
            );
    }

    pub(crate) fn read_settings(
        &self,
        host: crate::HostPreferencesState
    ) -> Result<crate::SettingsSnapshot, String> {
        let _operation = self.begin_operation()?;
        // Only persistence is serialized here. Discovery never holds this lock.
        let _settings = self
            .settings_operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .clone()
            .ok_or("Nanika is still starting. Try loading Settings again.")?;
        let mut applications = self
            .settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        applications.refresh_lifecycle(&runtime);
        let extensions = applications
            .lifecycle
            .iter()
            .map(|entry| crate::ExtensionSettings {
                icon_url: entry.icon_url.clone(),
                configuration: entry.configuration.clone(),
                info: entry.info.clone(),
                application: applications.latest.get(&entry.info.id).cloned()
            })
            .collect();
        Ok(crate::SettingsSnapshot {
            navigation: Default::default(),
            lifecycle_revision: applications.lifecycle_revision,
            maximized: false,
            version: env!("CARGO_PKG_VERSION"),
            session_id: applications.session_id,
            platform: nanika_platform::target_platform(),
            localization: host.localization,
            general: host.preferences,
            general_sections: crate::general_settings::sections(),
            extensions
        })
    }

    pub(crate) fn reserve_localization_read(
        &self
    ) -> Result<crate::LocalizationReadPermit, OperationError> {
        crate::LocalizationReadPermit::acquire(Arc::clone(&self._localization_reads))
    }

    pub(crate) fn read_localization_resources(
        &self,
        request: crate::LocalizationResourceRequest
    ) -> Result<Arc<nanika_localization::PreparedResources>, OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::ApplicationShuttingDown, detail))?;
        let shared = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        request.authorize_session(
            shared.session.as_ref(),
            &self
                .settings_applications
                .lock()
                .unwrap_or_else(|error| error.into_inner())
        )?;
        let runtime = shared
            .runtime
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        drop(shared);
        match request {
            crate::LocalizationResourceRequest::Settings { scope, .. } => {
                runtime.localization_resources(&scope, None)
            }
            crate::LocalizationResourceRequest::Launcher {
                scope, instance_id, ..
            } => runtime.localization_resources(&scope, Some(instance_id))
        }
    }

    pub(crate) fn invoke_settings_action(
        &self,
        request: crate::SettingsActionRequest
    ) -> Result<(), OperationError> {
        let _operation = self
            .begin_operation()
            .map_err(|detail| OperationError::with_detail(Code::RuntimeUnavailable, detail))?;
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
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

    pub(crate) fn validate_settings_destination(&self, extension_id: &str) -> Result<(), String> {
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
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

    pub(crate) fn search_settings(&self, query: &str) -> Vec<crate::SettingsSearchEntry> {
        let catalog = {
            let applications = self
                .settings_applications
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            Arc::clone(&applications.search)
        };
        catalog.search(query)
    }

    pub(crate) fn set_extension_enabled(
        &self,
        extension_id: &str,
        enabled: bool
    ) -> Result<(), nanika_host::LifecycleFailure> {
        // Drain admitted view submissions before inspecting instance work, and keep
        // admission closed until retirement settles. Protocol readers remain independent.
        let _operation = self
            .operations
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if self.stopping.load(Ordering::Acquire) || self._quit_approved.load(Ordering::Acquire) {
            return Err(nanika_host::LifecycleFailure::new(
                Code::ApplicationShuttingDown
            ));
        }
        if !nanika_foundation::is_valid_extension_id(extension_id) {
            return Err(nanika_host::LifecycleFailure::new(
                nanika_host::OperationErrorCode::ExtensionUnavailable
            ));
        }
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .clone()
            .ok_or_else(|| {
                nanika_host::LifecycleFailure::new(
                    nanika_host::OperationErrorCode::RuntimeUnavailable
                )
            })?;
        let receipt = runtime.set_extension_enabled(extension_id, enabled)?;
        receipt.recv().map_err(|_| {
            nanika_host::LifecycleFailure::new(
                nanika_host::OperationErrorCode::ExtensionLifecycleUnconfirmed
            )
        })?
    }

    pub(crate) fn save_settings(
        &self,
        request: crate::SaveSettingsRequest,
        progress: impl Fn(crate::SettingsApplicationUpdate) + Send + Sync + 'static
    ) -> Result<
        (
            crate::SettingsApplicationUpdate,
            nanika_host::ConfigurationSaveReceipt
        ),
        nanika_host::ConfigurationSaveError
    > {
        let _operation = self.begin_operation().map_err(|detail| {
            nanika_host::ConfigurationSaveError::rejected(OperationError::with_detail(
                Code::RuntimeUnavailable,
                detail
            ))
        })?;
        let _settings = self
            .settings_operation_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        crate::validate_settings_request(&request)
            .map_err(nanika_host::ConfigurationSaveError::rejected)?;
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .clone()
            .ok_or_else(|| {
                nanika_host::ConfigurationSaveError::rejected(OperationError::new(
                    Code::RuntimeUnavailable
                ))
            })?;
        let id = self.next_settings_request.fetch_add(1, Ordering::Relaxed);
        let update = crate::SettingsApplicationUpdate {
            request_id: id,
            extension_id: request.extension_id.clone(),
            resource_scope: runtime.localization_scope(&request.extension_id),
            key: request.key.clone(),
            result: crate::SettingsSaveResult::Running { progress: None }
        };
        let pending = update.clone();
        let receipt = runtime.save_configuration(
            &request.extension_id,
            format!("settings-{id}"),
            request.key,
            request.value,
            Arc::new(move |value| {
                let mut update = pending.clone();
                update.result = crate::SettingsSaveResult::Running {
                    progress: Some(value)
                };
                progress(update);
            })
        )?;
        self.publish_settings_application(update.clone());
        Ok((update, receipt))
    }

    pub(crate) fn publish_settings_application(&self, update: crate::SettingsApplicationUpdate) {
        let delivery = self
            .settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .record(update);
        self._deliver_settings(delivery);
    }

    pub(crate) fn acknowledge_settings_delivery(&self, delivery_id: u64) {
        let delivery = self
            .settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .acknowledge(delivery_id);
        self._deliver_settings(delivery);
    }

    pub(crate) fn settings_closed(&self) {
        if let Err(error) = self.send_settings_event(crate::SettingsEvent::Closed) {
            tracing::error!(%error, "settings close notification failed");
        }
    }

    pub(crate) fn shortcut_recorded(&self) {
        if let Err(error) = self.send_settings_event(crate::SettingsEvent::ShortcutPressed) {
            tracing::error!(%error, "settings shortcut notification failed");
        }
    }

    pub(crate) fn send_settings_event(&self, event: crate::SettingsEvent) -> Result<(), String> {
        let mut applications = self
            .settings_applications
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let channel = applications
            .updates
            .as_ref()
            .ok_or("Settings channel is unavailable.")?;
        if let Err(error) = channel.send(event) {
            applications.updates = None;
            return Err(error.to_string());
        }
        Ok(())
    }

    /// Drain admitted shell operations before inspecting work. Holding the admission
    /// barrier across confirmation keeps new submissions from racing the decision;
    /// extension protocol readers and accepted native work remain independent.
    pub(crate) fn prepare_quit(&self, confirm: impl FnOnce() -> bool) -> bool {
        _prepare_quit(
            &self.operations,
            &self._quit_approved,
            || self.has_background_work(),
            confirm
        )
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.has_background_work())
    }

    pub(crate) fn shutdown(&self) {
        if self.stopping.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(thread) = self
            .initializer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            && thread.join().is_err()
        {
            tracing::error!("runtime initializer panicked");
        }
        let runtime = self
            .shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .clone();
        // Wake blocked protocol receivers before waiting for their shell callers.
        if let Some(runtime) = &runtime {
            runtime.request_shutdown();
        }
        let refresh = self
            ._launcher_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        drop(refresh);
        let language_refresh = self
            ._language_refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        drop(language_refresh);
        let _operations = self
            .operations
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if self
            .view_invalidation_wakes
            .send(ViewInvalidationDelivery::Shutdown)
            .is_err()
        {
            tracing::error!("view invalidation worker closed before shutdown was requested");
        }
        if self.wakes.send(SearchDelivery::Shutdown).is_err() {
            tracing::error!("search delivery worker closed before shutdown was requested");
        }
        if let Some(thread) = self
            .dispatcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            && thread.join().is_err()
        {
            tracing::error!("search delivery worker panicked");
        }
        if let Some(thread) = self
            .view_invalidation_dispatcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            && thread.join().is_err()
        {
            tracing::error!("view invalidation worker panicked");
        }
        if let Some(runtime) = runtime {
            runtime.shutdown();
        }
        self.instance
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(thread) = self
            .instance_bridge
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            && thread.join().is_err()
        {
            tracing::error!("instance bridge panicked");
        }
        self.hotkey_timing
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        self.diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
    }

    fn _deliver_settings(
        &self,
        delivery: Option<(
            tauri::ipc::Channel<crate::SettingsEvent>,
            crate::SettingsEvent
        )>
    ) {
        if let Some((channel, event)) = delivery
            && let Err(error) = channel.send(event)
        {
            tracing::error!(%error, "settings Channel send failed");
            self.settings_applications
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .disconnect(channel.id());
        }
    }
}

impl Drop for DesktopState {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub(crate) fn apply_invocation_completion(
    completion: nanika_host::RuntimeInvocationCompletion,
    apply: impl FnOnce(nanika_protocol::NavigationEffect) -> Result<(), OperationError>
) -> Result<(), OperationError> {
    let nanika_host::ExtensionInvocationOutcome::Completed { effect, .. } = completion.outcome
    else {
        return Err(OperationError::new(Code::Cancelled));
    };
    apply(effect)
}

pub(crate) fn close_runtime_view(
    runtime: &nanika_host::RuntimeService,
    extension_id: &str,
    instance_id: u64,
    generation: u64,
    view_id: &str,
    revision: u64
) -> Result<(), OperationError> {
    if runtime.instance_id(extension_id) != Some(instance_id) {
        return Ok(());
    }
    runtime
        .close_view(extension_id, instance_id, generation, view_id, revision)?
        .recv()
        .map_err(|_| {
            OperationError::with_detail(
                Code::ViewOperationUnconfirmed,
                "Extension closed without acknowledging view closure."
            )
        })??;
    Ok(())
}

fn retire_views(runtime: Option<Arc<nanika_host::RuntimeService>>, session: Option<SearchSession>) {
    let (Some(runtime), Some(session)) = (runtime, session) else {
        return;
    };
    if session.navigation.stack.is_empty() {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        for route in session.navigation.stack.into_iter().rev() {
            if let Err(error) = close_runtime_view(
                &runtime,
                &route.extension_id,
                route.instance_id,
                route.generation,
                &route.view_id,
                route.revision
            ) {
                tracing::error!(%error, view_id = route.view_id, "could not close retired extension view");
            }
        }
    });
}

fn _prepare_quit(
    operations: &RwLock<()>,
    approved: &AtomicBool,
    has_work: impl FnOnce() -> bool,
    confirm: impl FnOnce() -> bool
) -> bool {
    let _operations = operations
        .write()
        .unwrap_or_else(|error| error.into_inner());
    if has_work() && !confirm() {
        return false;
    }
    approved.store(true, Ordering::Release);
    true
}

#[cfg(test)]
#[path = "../tests/DesktopState.rs"]
mod tests;
