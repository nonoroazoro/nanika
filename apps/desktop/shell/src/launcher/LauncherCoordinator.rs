use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nanika_host::{OperationError, OperationErrorCode as Code, RuntimeService};
use nanika_localization::LocalizationSnapshot;

use super::search_delivery::{SearchDelivery, run_delivery as run_search_delivery};
use super::view_invalidation_delivery::{
    ViewInvalidationDelivery, apply_completion, apply_failure, close_runtime_view, refresh_route,
    run_delivery as run_invalidation_delivery
};
use super::{
    ApplicationSnapshot, ComposerDropEvent, ConfigurationMenuRequest, ContextMenuRequest,
    DesktopRuntime, InvokeCandidateRequest, MenuTarget, NavigationPlan, PickComposerFilesRequest,
    PublishQueryRequest, ReadResultsRequest, ReadTextRequest, RootSearchSnapshot, SearchSession,
    TextReadSignal, ViewEventReceipt, ViewEventRequest, ViewOperation, composer_files
};
use crate::worker::{CoalescedMode, CoalescedWorker};
use crate::{OperationGuard, OperationKind, ShellLifecycle};

const DEFAULT_TEXT_READ_TIMEOUT: Duration = Duration::from_secs(3);

type DismissCallback = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;
type DirectoryAuthority = (Arc<Mutex<()>>, Arc<RuntimeService>, String);

/// Coordinates Root Search sessions, modeless view navigation, and event-driven text reads.
pub(crate) struct LauncherCoordinator {
    _lifecycle: Arc<ShellLifecycle>,
    _shared: Arc<Mutex<DesktopRuntime>>,
    _next_session_id: AtomicU64,
    _wakes: SyncSender<SearchDelivery>,
    _dispatcher: Mutex<Option<JoinHandle<()>>>,
    _invalidation_wakes: SyncSender<ViewInvalidationDelivery>,
    _invalidation_dispatcher: Mutex<Option<JoinHandle<()>>>,
    _refresh: Mutex<Option<CoalescedWorker>>,
    _text_signal: Arc<TextReadSignal>,
    _text_read_timeout: Duration,
    _on_dismiss: Mutex<Option<DismissCallback>>,
    _shutdown: AtomicBool
}

impl LauncherCoordinator {
    pub(crate) fn new(
        lifecycle: Arc<ShellLifecycle>,
        localization: LocalizationSnapshot
    ) -> Result<Self, String> {
        Self::with_text_read_timeout(lifecycle, localization, DEFAULT_TEXT_READ_TIMEOUT)
    }

    pub(crate) fn with_text_read_timeout(
        lifecycle: Arc<ShellLifecycle>,
        localization: LocalizationSnapshot,
        text_read_timeout: Duration
    ) -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(DesktopRuntime {
            localization,
            ..Default::default()
        }));
        let text_signal = Arc::new(TextReadSignal::default());

        let refresh_state = Arc::clone(&shared);
        let refresh = CoalescedWorker::spawn(
            "nanika-launcher-refresh",
            CoalescedMode::JoinActive,
            move || {
                let (runtime, generation) = {
                    let state = refresh_state
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    let Some(runtime) = &state.runtime else {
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
                if let Err(errors) = runtime.refresh_root_search(generation) {
                    for warning in errors {
                        tracing::warn!(
                            extension_id = warning.extension_id,
                            error = %warning.error,
                            "launcher catalog refresh failed"
                        );
                    }
                }
            }
        )
        .map_err(|error| error.to_string())?;

        let (wakes, receiver) = mpsc::sync_channel(1);
        let worker_state = Arc::clone(&shared);
        let worker_signal = Arc::clone(&text_signal);
        let dispatcher = std::thread::Builder::new()
            .name("nanika-search-delivery".to_owned())
            .spawn(move || run_search_delivery(&worker_state, receiver, Some(&worker_signal)))
            .map_err(|error| error.to_string())?;

        let (invalidation_wakes, invalidation_receiver) = mpsc::sync_channel(1);
        let invalidation_state = Arc::clone(&shared);
        let invalidation_search_wakes = wakes.clone();
        let invalidation_signal = Arc::clone(&text_signal);
        let invalidation_dispatcher = std::thread::Builder::new()
            .name("nanika-view-invalidation".to_owned())
            .spawn(move || {
                run_invalidation_delivery(
                    &invalidation_state,
                    invalidation_receiver,
                    &invalidation_search_wakes,
                    Some(&invalidation_signal)
                )
            })
            .map_err(|error| error.to_string())?;

        Ok(Self {
            _lifecycle: lifecycle,
            _shared: shared,
            _next_session_id: AtomicU64::new(1),
            _wakes: wakes,
            _dispatcher: Mutex::new(Some(dispatcher)),
            _invalidation_wakes: invalidation_wakes,
            _invalidation_dispatcher: Mutex::new(Some(invalidation_dispatcher)),
            _refresh: Mutex::new(Some(refresh)),
            _text_signal: text_signal,
            _text_read_timeout: text_read_timeout,
            _on_dismiss: Mutex::new(None),
            _shutdown: AtomicBool::new(false)
        })
    }

    pub(crate) fn attach_dismiss(&self, dismiss: DismissCallback) {
        *self
            ._on_dismiss
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(dismiss);
    }

    pub(crate) fn runtime(&self) -> Option<Arc<RuntimeService>> {
        self._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .clone()
    }

    pub(crate) fn search_wake_sender(&self) -> SyncSender<SearchDelivery> {
        self._wakes.clone()
    }

    pub(crate) fn invalidation_wake_sender(&self) -> SyncSender<ViewInvalidationDelivery> {
        self._invalidation_wakes.clone()
    }

    pub(crate) fn install_runtime(
        &self,
        runtime: Arc<RuntimeService>
    ) -> Result<(), OperationError> {
        let mut state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(session) = &mut state.session {
            session.generation = runtime
                .begin_query(session.query.clone())
                .map_err(|error| {
                    tracing::warn!(%error, "initial runtime search query failed");
                    OperationError::new(Code::SearchUnavailable)
                })?;
        }
        state.runtime = Some(runtime);
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn publish_localization(&self, localization: LocalizationSnapshot) {
        {
            let mut state = self
                ._shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if localization.revision <= state.localization.revision {
                return;
            }
            state.localization = localization;
        }
        self.wake();
    }

    pub(crate) fn launcher_opened(&self) {
        if self._lifecycle.is_stopping() {
            return;
        }
        if let Some(refresh) = self
            ._refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            refresh.wake();
        }
    }

    pub(crate) fn preferred_window_size(&self) -> nanika_host::PreferredWindowSize {
        let state = self
            ._shared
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

    pub(crate) fn authorize_session(&self, session_id: u64) -> Result<(), OperationError> {
        let state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?
            .authorize(session_id)
    }

    pub(crate) fn open_session(
        &self,
        updates: tauri::ipc::Channel<RootSearchSnapshot>,
        composer_drops: tauri::ipc::Channel<ComposerDropEvent>
    ) -> Result<ApplicationSnapshot, OperationError> {
        let _operation =
            OperationGuard::acquire(&self._lifecycle, OperationKind::SessionLifecycle)?;
        let id = self._next_session_id.fetch_add(1, Ordering::Relaxed);
        let mut state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut session = SearchSession::new(id, updates, composer_drops);
        if let Some(runtime) = &state.runtime {
            session.generation = runtime.begin_query("").map_err(|error| {
                tracing::warn!(%error, "session open search query failed");
                OperationError::new(Code::SessionOpenFailed)
            })?;
        }
        let previous = state.session.replace(session);
        let runtime = state.runtime.clone();
        let localization = state.localization;
        drop(state);
        self._text_signal.notify();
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
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::QuerySubmission)?;
        request.validate()?;
        let mut state = self
            ._shared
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
                .map_err(|error| {
                    tracing::warn!(%error, "search query submission failed");
                    OperationError::new(Code::SearchSubmissionFailed)
                })?
        } else {
            0
        };
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn read_results(&self, request: ReadResultsRequest) -> Result<(), OperationError> {
        let mut state = self
            ._shared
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
            ._shared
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
            tracing::debug!(
                session_id,
                revision,
                elapsed_ms = ?elapsed,
                "frontend received search update"
            );
        } else {
            return Err(OperationError::new(Code::SearchAcknowledgementFailed));
        }
        drop(state);
        self.wake();
        Ok(())
    }

    pub(crate) fn close_session(&self, session_id: u64) {
        let mut state = self
            ._shared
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
        self._text_signal.notify();
        retire_views(runtime, previous);
        self.wake();
    }

    pub(crate) fn startup_diagnostic(
        &self,
        session_id: u64
    ) -> Result<nanika_host::LifecycleFailure, OperationError> {
        let _operation =
            OperationGuard::acquire(&self._lifecycle, OperationKind::SessionLifecycle)?;
        self._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .startup_diagnostic(session_id)
    }

    pub(crate) fn fail_startup(&self, error: OperationError) {
        tracing::error!(%error, "runtime initialization failed");
        self._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .fail_startup(error);
        self.wake();
    }

    pub(crate) fn verify_session(&self, session_id: u64) -> Result<(), OperationError> {
        let state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if state
            .session
            .as_ref()
            .is_some_and(|session| session.id == session_id)
        {
            Ok(())
        } else {
            Err(OperationError::new(Code::SessionUnavailable))
        }
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.has_background_work())
    }

    pub(crate) fn menu_actions(
        &self,
        request: &ContextMenuRequest
    ) -> Result<Vec<nanika_protocol::Action>, OperationError> {
        let state = self
            ._shared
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
        request: &ContextMenuRequest,
        action_id: String,
        confirmed: bool,
        disable_confirmation: bool
    ) -> Result<Option<ViewEventReceipt>, OperationError> {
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
            MenuTarget::Search {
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
                    invocation,
                    disable_confirmation
                })
                .map(|navigation_revision| {
                    Some(ViewEventReceipt {
                        view_revision: 0,
                        navigation_revision
                    })
                }),
            MenuTarget::View {
                route_id,
                revision,
                item_id
            } => self
                .run_view_event(
                    ViewEventRequest {
                        session_id: request.session_id,
                        route_id: *route_id,
                        revision: *revision,
                        operation: ViewOperation::Event {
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

    pub(crate) fn configuration_menu_authority(
        &self,
        request: &ConfigurationMenuRequest
    ) -> Result<(Arc<RuntimeService>, String), OperationError> {
        let state = self
            ._shared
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

    pub(crate) fn configuration_menu(
        &self,
        request: &ConfigurationMenuRequest
    ) -> Result<nanika_host::ConfigurationMenu, OperationError> {
        let (runtime, extension_id) = self.configuration_menu_authority(request)?;
        runtime.configuration_menu(&extension_id, request.instance_id)
    }

    pub(crate) fn directory_configuration_authority(
        &self,
        request: &ConfigurationMenuRequest,
        key: &str
    ) -> Result<DirectoryAuthority, OperationError> {
        let state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        let route = session.directory_configuration_route(request, key)?;
        let runtime = state
            .runtime
            .clone()
            .ok_or_else(|| OperationError::new(Code::RuntimeUnavailable))?;
        Ok((
            Arc::clone(&session.view_operation_lock),
            runtime,
            route.extension_id.clone()
        ))
    }

    pub(crate) fn verify_directory_configuration_route(
        &self,
        request: &ConfigurationMenuRequest,
        key: &str
    ) -> Result<(), OperationError> {
        let state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let session = state
            .session
            .as_ref()
            .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?;
        session.directory_configuration_route(request, key)?;
        Ok(())
    }

    pub(crate) fn verify_composer_file_pick(
        &self,
        request: &PickComposerFilesRequest
    ) -> Result<(), OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::FilePick)?;
        let state = self
            ._shared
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
        request: &PickComposerFilesRequest,
        parts: &[nanika_protocol::ConversationPromptPart]
    ) -> Result<(), OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::FilePick)?;
        let mut state = self
            ._shared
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
            let Ok(_operation) = OperationGuard::acquire(&self._lifecycle, OperationKind::FilePick)
            else {
                return;
            };
            let state = self
                ._shared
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
        let validated = composer_files::validate_composer_files(paths);
        let Ok(_operation) = OperationGuard::acquire(&self._lifecycle, OperationKind::FilePick)
        else {
            return;
        };
        let (channel, event) = {
            let mut state = self
                ._shared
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
                    ComposerDropEvent::Files {
                        route_id: target.1,
                        binding: target.2,
                        x,
                        y,
                        files
                    }
                }
                Err(error) => ComposerDropEvent::Error {
                    route_id: target.1,
                    binding: target.2,
                    x,
                    y,
                    error
                }
            };
            (session.composer_drops.clone(), event)
        };
        let _ = channel.send(event);
    }

    pub(crate) fn run_invocation(
        &self,
        request: &InvokeCandidateRequest
    ) -> Result<u64, OperationError> {
        let _operation =
            OperationGuard::acquire(&self._lifecycle, OperationKind::CandidateInvocation)?;
        let operation_lock = {
            let state = self
                ._shared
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
        let (runtime, query, snapshot, cleared) = {
            let mut state = self
                ._shared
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
                .ok_or_else(|| OperationError::new(Code::SearchChanged))?;
            let cleared = session.navigation.clear_error();
            (runtime, session.query.clone(), snapshot, cleared)
        };
        if cleared {
            self.wake();
        }
        let generation = snapshot.generation;
        let result = (|| {
            let completion = runtime.invoke_with_usage_and_options(
                &snapshot,
                nanika_host::RuntimeInvocation {
                    extension_id: &request.extension_id,
                    entry_id: &request.entry_id,
                    action_id: &request.action_id,
                    query_context: &query,
                    invocation: request.invocation,
                    disable_confirmation: request.disable_confirmation
                }
            )?;
            let instance_id = completion.instance_id;
            _apply_invocation_completion(completion, |effect| {
                self._apply_navigation(
                    request.session_id,
                    &runtime,
                    (&request.extension_id, instance_id, generation),
                    effect,
                    None,
                    false
                )
            })
        })();
        let navigation_revision = self._finish_navigation(request.session_id, result.clone());
        result.and_then(|()| {
            navigation_revision.ok_or_else(|| OperationError::new(Code::SessionUnavailable))
        })
    }

    /// Event-driven read of an extension text source: never polls and rechecks authority before delivery.
    pub(crate) fn read_text(
        &self,
        request: ReadTextRequest
    ) -> Result<nanika_protocol::SourceChunk, OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::TextRead)?;
        let (runtime, route) = {
            let state = self
                ._shared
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
                .map_err(|reason| {
                    tracing::debug!(%reason, "text read route changed");
                    OperationError::new(Code::TextSourceChanged)
                })?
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
        let seen = self._text_signal.version();
        let receiver = runtime.read_text_with_wake(
            &route.extension_id,
            route.instance_id,
            route.generation,
            route.view_id.clone(),
            request.read.clone(),
            self._text_waker()
        )?;
        self._wait_text_read(&request, &route, receiver, seen)
    }

    fn _text_waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let wake_signal = Arc::clone(&self._text_signal);
        Arc::new(move || wake_signal.notify())
    }

    pub(crate) fn run_view_event(
        &self,
        request: ViewEventRequest,
        menu_revision: Option<u64>
    ) -> Result<ViewEventReceipt, OperationError> {
        let _operation = OperationGuard::acquire(&self._lifecycle, OperationKind::ViewInteraction)?;
        let operation_lock = {
            let state = self
                ._shared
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
        let (runtime, route, cleared) = {
            let mut state = self
                ._shared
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
            let route = session
                .navigation
                .authorize_input(&request, menu_revision)?
                .clone();
            session.navigation.admit_input(&request)?;
            let cleared = session.navigation.clear_error();
            (runtime, route, cleared)
        };
        if cleared {
            self.wake();
        }
        let closing = matches!(request.operation, ViewOperation::Back);
        let result: Result<u64, OperationError> = (|| {
            let completion = if let ViewOperation::Event { event } = request.operation {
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
            let completion = completion
                .recv()
                .map_err(|_| OperationError::new(Code::ViewOperationUnconfirmed))??;
            if let Some(view) = completion.view {
                let mut state = self
                    ._shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let valid = state
                    .session
                    .as_mut()
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))
                    .and_then(|session| {
                        session.authorize(request.session_id)?;
                        session
                            .navigation
                            .authorize_view(route.route_id, route.revision)
                            .map_err(|reason| {
                                tracing::debug!(%reason, "view changed before operation completed");
                                OperationError::new(Code::ViewChanged)
                            })?;
                        runtime.with_extension_instance(
                            &route.extension_id,
                            route.instance_id,
                            || {
                                session.navigation.replace_view(
                                    route.route_id,
                                    completion.revision,
                                    view
                                );
                            }
                        );
                        Ok(())
                    });
                if let Err(primary) = valid {
                    let cleanup = NavigationPlan::orphan_push_target(
                        state.session.as_ref().map(|session| &session.navigation),
                        &route.extension_id,
                        route.instance_id,
                        &completion.effect
                    );
                    drop(state);
                    self._text_signal.notify();
                    if let Some((view_id, revision)) = cleanup {
                        close_runtime_view(
                            &runtime,
                            &route.extension_id,
                            route.instance_id,
                            route.generation,
                            &view_id,
                            revision
                        )
                        .map_err(|cleanup_error| {
                            NavigationPlan::wrap_cleanup_error(Some(primary.clone()), cleanup_error)
                        })?;
                    }
                    return Err(primary);
                }
                drop(state);
                self._text_signal.notify();
            }
            self._apply_navigation(
                request.session_id,
                &runtime,
                (&route.extension_id, route.instance_id, route.generation),
                completion.effect,
                Some(route.route_id),
                closing
            )?;
            Ok(completion.revision)
        })();
        let navigation_revision = self._finish_navigation(
            request.session_id,
            result.as_ref().map(|_| ()).map_err(Clone::clone)
        );
        result.and_then(|view_revision| {
            Ok(ViewEventReceipt {
                view_revision,
                navigation_revision: navigation_revision
                    .ok_or_else(|| OperationError::new(Code::SessionUnavailable))?
            })
        })
    }

    pub(crate) fn shutdown(&self) {
        if self._shutdown.swap(true, Ordering::AcqRel) {
            return;
        }
        self._text_signal.notify();
        let refresh = self
            ._refresh
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        drop(refresh);
        if self
            ._invalidation_wakes
            .send(ViewInvalidationDelivery::Shutdown)
            .is_err()
        {
            tracing::error!("view invalidation worker closed before shutdown was requested");
        }
        if self._wakes.send(SearchDelivery::Shutdown).is_err() {
            tracing::error!("search delivery worker closed before shutdown was requested");
        }
        let dispatcher = self
            ._dispatcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(thread) = dispatcher
            && thread.join().is_err()
        {
            tracing::error!("search delivery worker panicked");
        }
        let invalidation = self
            ._invalidation_dispatcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(thread) = invalidation
            && thread.join().is_err()
        {
            tracing::error!("view invalidation worker panicked");
        }
    }

    fn wake(&self) {
        if matches!(
            self._wakes.try_send(SearchDelivery::Wake),
            Err(TrySendError::Disconnected(_))
        ) {
            tracing::error!("search delivery worker is closed");
        }
    }

    fn _apply_navigation(
        &self,
        session_id: u64,
        runtime: &RuntimeService,
        origin: (&str, u64, u64),
        effect: nanika_protocol::NavigationEffect,
        expected_route: Option<u64>,
        already_closed: bool
    ) -> Result<(), OperationError> {
        let (extension_id, instance_id, generation) = origin;
        if runtime.instance_id(extension_id) != Some(instance_id) {
            return Err(OperationError::new(Code::ExtensionUnavailable));
        }
        let plan = {
            let state = self
                ._shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(session) = state
                .session
                .as_ref()
                .filter(|session| session.id == session_id)
            else {
                let cleanup = NavigationPlan::orphan_push_target(
                    state.session.as_ref().map(|session| &session.navigation),
                    extension_id,
                    instance_id,
                    &effect
                );
                drop(state);
                if let Some((view_id, revision)) = cleanup {
                    close_runtime_view(
                        runtime,
                        extension_id,
                        instance_id,
                        generation,
                        &view_id,
                        revision
                    )
                    .map_err(|cleanup_error| {
                        NavigationPlan::wrap_cleanup_error(None, cleanup_error)
                    })?;
                }
                return Ok(());
            };
            NavigationPlan::prepare(
                &session.navigation,
                (extension_id, instance_id),
                generation,
                &effect,
                expected_route,
                already_closed
            )
        };
        let mut closed_route_ids = Vec::new();
        for route in plan.routes_to_close {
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
                        ._shared
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    if let Some(session) = state
                        .session
                        .as_mut()
                        .filter(|session| session.id == session_id)
                    {
                        NavigationPlan::rollback_partial(
                            &mut session.navigation,
                            &closed_route_ids
                        );
                    }
                    drop(state);
                    self._text_signal.notify();
                }
                return Err(error);
            }
            closed_route_ids.push(route.route_id);
        }
        let (cleanup, retired, applied, result) = {
            let mut state = self
                ._shared
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let active_navigation = state.session.as_ref().map(|session| &session.navigation);
            let cleanup = NavigationPlan::orphan_push_target(
                active_navigation,
                extension_id,
                instance_id,
                &effect
            );
            let retired = state
                .session
                .as_ref()
                .is_none_or(|session| session.id != session_id);
            let Some(info) = runtime
                .extension_info()
                .into_iter()
                .find(|info| info.id == extension_id)
            else {
                if let Some(session) = state
                    .session
                    .as_mut()
                    .filter(|session| session.id == session_id)
                {
                    NavigationPlan::rollback_partial(&mut session.navigation, &closed_route_ids);
                }
                drop(state);
                self._text_signal.notify();
                return Err(OperationError::new(Code::ExtensionUnavailable));
            };
            let mut applied = false;
            let result = if let Some(session) = state
                .session
                .as_mut()
                .filter(|session| session.id == session_id)
            {
                match runtime.with_extension_instance(extension_id, instance_id, || {
                    applied = true;
                    NavigationPlan::commit(
                        &mut session.navigation,
                        &info,
                        instance_id,
                        generation,
                        effect,
                        expected_route,
                        &closed_route_ids
                    )
                }) {
                    Some(commit) => commit,
                    None => {
                        NavigationPlan::rollback_partial(
                            &mut session.navigation,
                            &closed_route_ids
                        );
                        Err(OperationError::new(Code::ExtensionUnavailable))
                    }
                }
            } else {
                Ok(())
            };
            (cleanup, retired, applied, result)
        };
        self._text_signal.notify();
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
            .map_err(|cleanup_error| {
                NavigationPlan::wrap_cleanup_error(result.as_ref().err().cloned(), cleanup_error)
            })?;
        }
        result?;
        if plan.dismiss
            && applied
            && let Some(dismiss) = self
                ._on_dismiss
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .as_ref()
                .cloned()
        {
            dismiss().map_err(|error| {
                tracing::warn!(%error, "launcher dismiss after action failed");
                OperationError::new(Code::WindowCloseFailed)
            })?;
        }
        if plan.restore_parent && applied {
            let parent = {
                let state = self
                    ._shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                state
                    .session
                    .as_ref()
                    .filter(|session| session.id == session_id)
                    .and_then(|session| {
                        let route = session.navigation.stack.last()?;
                        let revocation_seq = session.navigation.text_revocation_seq(route.route_id);
                        Some((route.snapshot.clone(), revocation_seq))
                    })
            };
            if let Some((parent, revocation_seq)) = parent {
                let refreshed = refresh_route(&self._shared, runtime, &parent);
                let mut state = self
                    ._shared
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                runtime.with_extension_instance(&parent.extension_id, parent.instance_id, || {
                    match refreshed {
                        Ok(completion) => {
                            apply_completion(
                                &mut state,
                                session_id,
                                &parent,
                                completion.revision,
                                completion.view,
                                revocation_seq
                            );
                        }
                        Err(error) => {
                            apply_failure(&mut state, session_id, &parent, error);
                        }
                    }
                });
                drop(state);
                self._text_signal.notify();
            }
        }
        Ok(())
    }

    fn _finish_navigation(
        &self,
        session_id: u64,
        result: Result<(), OperationError>
    ) -> Option<u64> {
        let mut state = self
            ._shared
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let revision = state
            .session
            .as_mut()
            .filter(|session| session.id == session_id)
            .map(|session| session.navigation.complete_operation(result));
        drop(state);
        self._text_signal.notify();
        self.wake();
        revision
    }

    fn _wait_text_read(
        &self,
        request: &ReadTextRequest,
        route: &super::ExtensionViewSnapshot,
        receiver: mpsc::Receiver<Result<nanika_protocol::SourceChunk, OperationError>>,
        mut seen: u64
    ) -> Result<nanika_protocol::SourceChunk, OperationError> {
        let deadline = Instant::now() + self._text_read_timeout;
        loop {
            if self._lifecycle.is_shutting_down() {
                return Err(OperationError::new(Code::ApplicationShuttingDown));
            }
            let received = receiver.try_recv();
            {
                let state = self
                    ._shared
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
                    .map_err(|reason| {
                        tracing::debug!(%reason, "text revision changed during read");
                        OperationError::new(Code::TextSourceChanged)
                    })?;
                let current =
                    session
                        .navigation
                        .authorize_text_read(request)
                        .map_err(|reason| {
                            tracing::debug!(%reason, "text source changed during read");
                            OperationError::new(Code::TextSourceChanged)
                        })?;
                if current.instance_id != route.instance_id
                    || current.generation != route.generation
                {
                    return Err(OperationError::new(Code::TextSourceChanged));
                }
            }
            match received {
                Ok(result) => return result,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(OperationError::new(Code::ExtensionUnavailable));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            if Instant::now() >= deadline {
                return Err(OperationError::new(Code::TextReadTimeout));
            }
            seen = self._text_signal.wait_until(seen, deadline);
        }
    }
}

impl Drop for LauncherCoordinator {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn _apply_invocation_completion(
    completion: nanika_host::RuntimeInvocationCompletion,
    apply: impl FnOnce(nanika_protocol::NavigationEffect) -> Result<(), OperationError>
) -> Result<(), OperationError> {
    let nanika_host::ExtensionInvocationOutcome::Completed { effect, .. } = completion.outcome
    else {
        return Err(OperationError::new(Code::Cancelled));
    };
    apply(effect)
}

fn retire_views(runtime: Option<Arc<RuntimeService>>, session: Option<SearchSession>) {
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

#[cfg(test)]
#[path = "../../tests/launcher/LauncherCoordinator.rs"]
mod tests;
