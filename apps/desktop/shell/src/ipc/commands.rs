use nanika_host::{OperationError, OperationErrorCode as Code};
use tauri::Manager;

use crate::DesktopState;
use crate::OperationKind;
use crate::launcher::{
    ApplicationSnapshot, ComposerDropEvent, ConfigurationMenuOperation, ConfigurationMenuRequest,
    ContextMenuRequest, InvokeCandidateRequest, OpenLocalFileRequest, PickComposerFilesRequest,
    PublishQueryRequest, ReadResultsRequest, ReadTextRequest, RootSearchSnapshot, ViewEventReceipt,
    ViewEventRequest, composer_files
};
use crate::localization::{LocalizationResourceRequest, host_resources};
use crate::settings::{
    HostSettings, HostSettingsChange, HostSettingsFailure, SaveCommandPreferenceRequest,
    SaveSettingsRequest, SettingsActionRequest, SettingsApplicationUpdate, SettingsOperationError,
    SettingsSearchEntry, SettingsSnapshot, SettingsWriteResult, validate_settings_request
};
use crate::window::{
    FilePicker, LauncherVisibilityAction, SettingsWindow, SettingsWindowAction, settings_window,
    window_control
};

#[tauri::command]
pub(crate) fn read_startup_diagnostic(
    window: tauri::WebviewWindow,
    session_id: u64
) -> Result<nanika_host::LifecycleFailure, OperationError> {
    authorize_launcher(&window)?;
    window
        .state::<DesktopState>()
        .launcher()
        .startup_diagnostic(session_id)
}

#[tauri::command]
pub(crate) async fn read_configuration_menu(
    window: tauri::WebviewWindow,
    request: ConfigurationMenuRequest
) -> Result<nanika_host::ConfigurationMenu, OperationError> {
    authorize_launcher(&window)?;
    _run_op(Code::InvocationUnconfirmed, move || {
        window
            .state::<DesktopState>()
            .launcher()
            .configuration_menu(&request)
    })
    .await
}

#[tauri::command]
pub(crate) async fn invoke_configuration_menu(
    window: tauri::WebviewWindow,
    request: ConfigurationMenuRequest,
    operation: ConfigurationMenuOperation
) -> Result<(), SettingsOperationError> {
    authorize_launcher(&window)?;
    let app = window.app_handle().clone();
    _run_blocking(
        || OperationError::new(Code::InvocationUnconfirmed).into(),
        move || {
            let progress_owner = app.clone();
            let progress = move |update| {
                progress_owner
                    .state::<DesktopState>()
                    .settings()
                    .publish_application(update);
            };
            if let ConfigurationMenuOperation::PickDirectory { key } = operation {
                app.state::<DesktopState>().pick_view_directory(
                    &request,
                    key,
                    || _pick_directory(&window),
                    progress
                )
            } else {
                app.state::<DesktopState>()
                    .invoke_configuration_menu(&request, operation, progress)
            }
        }
    )
    .await
}

#[tauri::command]
pub(crate) fn read_context_menu(
    window: tauri::WebviewWindow,
    request: ContextMenuRequest
) -> Result<Vec<nanika_protocol::Action>, OperationError> {
    authorize_launcher(&window)?;
    window
        .state::<DesktopState>()
        .launcher()
        .menu_actions(&request)
}

#[tauri::command]
pub(crate) async fn invoke_context_menu(
    window: tauri::WebviewWindow,
    request: ContextMenuRequest,
    action_id: String,
    confirmed: bool,
    disable_confirmation: Option<bool>
) -> Result<Option<ViewEventReceipt>, OperationError> {
    authorize_launcher(&window)?;
    _run_op(Code::InvocationUnconfirmed, move || {
        window
            .state::<DesktopState>()
            .launcher()
            .invoke_menu_action(
                &request,
                action_id,
                confirmed,
                disable_confirmation.unwrap_or(false)
            )
    })
    .await
}

#[tauri::command]
pub(crate) async fn open_local_file(
    window: tauri::WebviewWindow,
    request: OpenLocalFileRequest
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    window
        .state::<DesktopState>()
        .launcher()
        .verify_session(request.session_id)?;
    let _in_flight = _LocalFileOpenSlot::acquire()?;
    _run_op(Code::ActionUnavailable, move || {
        use tauri_plugin_opener::OpenerExt;

        let _in_flight = _in_flight;
        let app = window.app_handle();
        let desktop = app.state::<DesktopState>();
        let _operation = desktop.begin_operation(OperationKind::LocalFileOpen)?;
        desktop.launcher().verify_session(request.session_id)?;
        if !_confirm_window_visible(&window) {
            return Err(OperationError::new(Code::SessionUnavailable));
        }
        let action =
            match crate::launcher::local_file_link::resolve_local_file_action(&request.target) {
                Ok(action) => action,
                Err(detail) => {
                    tracing::debug!(error = %detail, "local file link rejected");
                    return Err(OperationError::new(Code::ActionUnavailable));
                }
            };
        match action {
            crate::launcher::LocalFileAction::Open(path) => {
                tauri_plugin_opener::open_path(&path, None::<&str>)
            }
            crate::launcher::LocalFileAction::Reveal(path) => app.opener().reveal_item_in_dir(&path)
        }
        .map_err(|error| {
            tracing::debug!(error = %error, "local file opener failed");
            OperationError::new(Code::ActionUnavailable)
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn open_session(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    updates: tauri::ipc::Channel<RootSearchSnapshot>,
    composer_drops: tauri::ipc::Channel<ComposerDropEvent>
) -> Result<ApplicationSnapshot, OperationError> {
    authorize_launcher(&window)?;
    state.launcher().open_session(updates, composer_drops)
}

#[tauri::command]
pub(crate) async fn publish_query(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    request: PublishQueryRequest
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    state.launcher().publish_query(request)
}

#[tauri::command]
pub(crate) async fn acknowledge_search(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    session_id: u64,
    revision: u64
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    state.launcher().acknowledge_search(session_id, revision)?;
    window_control::sync_launcher_layout(&window)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "launcher layout sync failed");
            OperationError::new(Code::WindowResizeFailed)
        })
}

#[tauri::command]
pub(crate) async fn close_session(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    session_id: u64
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    state.launcher().close_session(session_id);
    Ok(())
}

#[tauri::command]
pub(crate) async fn invoke_candidate(
    window: tauri::WebviewWindow,
    request: InvokeCandidateRequest
) -> Result<u64, OperationError> {
    authorize_launcher(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::InvocationUnconfirmed, move || {
        app.state::<DesktopState>()
            .launcher()
            .run_invocation(&request)
    })
    .await
}

#[tauri::command]
pub(crate) async fn view_event(
    window: tauri::WebviewWindow,
    request: ViewEventRequest
) -> Result<ViewEventReceipt, OperationError> {
    authorize_launcher(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::ViewOperationUnconfirmed, move || {
        app.state::<DesktopState>()
            .launcher()
            .run_view_event(request, None)
    })
    .await
}

#[tauri::command]
pub(crate) async fn read_text(
    window: tauri::WebviewWindow,
    request: ReadTextRequest
) -> Result<nanika_protocol::SourceChunk, OperationError> {
    authorize_launcher(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::TextReadFailed, move || {
        app.state::<DesktopState>().launcher().read_text(request)
    })
    .await
}

#[tauri::command]
pub(crate) fn dismiss_launcher(window: tauri::WebviewWindow) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    window_control::request_launcher_visibility(
        window.app_handle(),
        LauncherVisibilityAction::Dismiss
    )
    .map_err(|error| {
        tracing::warn!(%error, "launcher dismiss failed");
        OperationError::new(Code::WindowCloseFailed)
    })
}

#[tauri::command]
pub(crate) async fn open_settings(
    window: tauri::WebviewWindow,
    extension_id: Option<String>
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::SettingsOpenFailed, move || {
        let desktop = app.state::<DesktopState>();
        let _operation = desktop.begin_operation(OperationKind::SettingsOpen)?;
        if let Some(id) = &extension_id {
            desktop.settings().validate_destination(id)?;
        }
        settings_window::show_settings(&app, extension_id).map_err(|error| {
            tracing::error!(%error, "could not open settings window");
            OperationError::new(Code::SettingsOpenFailed)
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn read_onboarding(
    window: tauri::WebviewWindow
) -> Result<crate::window::OnboardingSnapshot, OperationError> {
    authorize_onboarding(&window)?;
    let host = window.state::<HostSettings>().snapshot();
    Ok(crate::window::OnboardingSnapshot {
        shortcut: nanika_config::LauncherPreferences::DEFAULT_SHORTCUT.to_owned(),
        platform: nanika_platform::target_platform(),
        localization: host.localization
    })
}

#[tauri::command]
pub(crate) fn present_onboarding(window: tauri::WebviewWindow) -> Result<(), OperationError> {
    authorize_onboarding(&window)?;
    crate::window::onboarding::present(&window).map_err(|error| {
        tracing::warn!(%error, "onboarding presentation failed");
        OperationError::new(Code::SettingsReadyFailed)
    })
}

#[tauri::command]
pub(crate) async fn complete_onboarding(
    window: tauri::WebviewWindow,
    shortcut: Option<String>
) -> Result<(), HostSettingsFailure> {
    authorize_onboarding(&window)?;
    let _ = window.set_closable(false);
    let app = window.app_handle().clone();
    let onboarding = window.clone();
    let result = _run_blocking(
        || OperationError::new(Code::PreferencesUnconfirmed).into(),
        move || {
            let desktop = app.state::<DesktopState>();
            {
                let _operation = desktop.begin_operation(OperationKind::HostSettings)?;
                let outcome = app.state::<HostSettings>().save(
                    &app,
                    HostSettingsChange::LauncherShortcut(shortcut.clone()),
                    |localization| {
                        desktop.publish_localization(localization);
                    }
                )?;
                if let Some(failure) = outcome.error {
                    return Err(failure);
                }
                if outcome.saved.launcher_shortcut.binding() != shortcut.as_deref()
                    || outcome
                        .effective
                        .as_ref()
                        .and_then(|prefs| prefs.launcher_shortcut.binding())
                        != shortcut.as_deref()
                {
                    return Err(OperationError::new(Code::PreferencesUnconfirmed).into());
                }
            }
            desktop.activate_post_onboarding(&app)?;
            onboarding.close().map_err(|error| {
                tracing::warn!(%error, "onboarding window close failed");
                OperationError::new(Code::WindowCloseFailed)
            })?;
            Ok(())
        }
    )
    .await;
    if result.is_err() {
        let _ = window.set_closable(true);
    }
    result
}

#[tauri::command]
pub(crate) fn cancel_onboarding(window: tauri::WebviewWindow) -> Result<(), OperationError> {
    authorize_onboarding(&window)?;
    window.close().map_err(|error| {
        tracing::warn!(%error, "onboarding cancel close failed");
        OperationError::new(Code::WindowCloseFailed)
    })
}

#[tauri::command]
pub(crate) fn settings_ready(window: tauri::WebviewWindow) -> Result<bool, OperationError> {
    authorize_settings(&window)?;
    settings_window::ready(&window).map_err(|error| {
        tracing::warn!(%error, "settings window ready failed");
        OperationError::new(Code::SettingsReadyFailed)
    })?;
    Ok(crate::adapters::CUSTOM_SETTINGS_CONTROLS)
}

#[tauri::command]
pub(crate) fn settings_window_action(
    window: tauri::WebviewWindow,
    action: SettingsWindowAction
) -> Result<(), OperationError> {
    authorize_settings(&window)?;
    let code = match &action {
        SettingsWindowAction::Drag => Code::WindowDragFailed,
        SettingsWindowAction::Minimize => Code::WindowMinimizeFailed,
        SettingsWindowAction::ToggleMaximize => Code::WindowResizeFailed,
        SettingsWindowAction::Close => Code::WindowCloseFailed
    };
    settings_window::action(&window, action).map_err(|error| {
        tracing::warn!(%error, "settings window action failed");
        OperationError::new(code)
    })
}

#[tauri::command]
pub(crate) async fn read_settings(
    window: tauri::WebviewWindow,
    updates: Option<tauri::ipc::JavaScriptChannelId>
) -> Result<SettingsSnapshot, OperationError> {
    authorize_settings(&window)?;
    // Window presentation must remain available even when reading configuration fails.
    if let Some(updates) = updates {
        let channel = updates.channel_on(window.as_ref().clone());
        let id = NEXT_SETTINGS_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        window
            .state::<DesktopState>()
            .settings()
            .subscribe(id, channel);
    }
    let app = window.app_handle().clone();
    _run_op(Code::SettingsReadFailed, move || {
        let general = app.state::<HostSettings>().snapshot();
        let navigation = window
            .state::<SettingsWindow>()
            .navigation
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let maximized = window.is_maximized().map_err(|error| {
            tracing::warn!(%error, "settings maximize query failed");
            OperationError::new(Code::SettingsReadFailed)
        })?;
        app.state::<DesktopState>()
            .settings()
            .read_settings(general, navigation, maximized)
    })
    .await
}

#[tauri::command]
pub(crate) async fn search_settings(
    window: tauri::WebviewWindow,
    query: String,
    results: tauri::ipc::Channel<Vec<SettingsSearchEntry>>
) -> Result<(), OperationError> {
    authorize_settings(&window)?;
    if query.chars().count() > nanika_search::MAX_QUERY_CHARS {
        return Err(OperationError::new(Code::SearchQueryTooLong));
    }
    let app = window.app_handle().clone();
    _run_op(Code::SettingsSearchFailed, move || {
        let entries = app
            .state::<DesktopState>()
            .settings()
            .search_settings(&query);
        results.send(entries).map_err(|error| {
            tracing::debug!(%error, "settings search channel closed");
            OperationError::new(Code::SettingsSearchFailed)
        })
    })
    .await
}

#[tauri::command]
pub(crate) fn acknowledge_settings_delivery(
    window: tauri::WebviewWindow,
    delivery_id: u64
) -> Result<(), OperationError> {
    authorize_settings(&window)?;
    window
        .state::<DesktopState>()
        .settings()
        .acknowledge_delivery(delivery_id);
    Ok(())
}

#[tauri::command]
pub(crate) async fn read_localization_resources(
    window: tauri::WebviewWindow,
    request: LocalizationResourceRequest
) -> Result<tauri::ipc::Response, OperationError> {
    match &request {
        LocalizationResourceRequest::Settings { .. } => authorize_settings(&window)?,
        LocalizationResourceRequest::Launcher { .. } => authorize_launcher(&window)?
    }
    let permit = window.state::<DesktopState>().reserve_localization_read()?;
    let app = window.app_handle().clone();
    _run_op(Code::LocalizationReadFailed, move || {
        let _permit = permit;
        let resources = app
            .state::<DesktopState>()
            .read_localization_resources(request)?;
        // Serialize while the bounded worker permit is held, never on the native event loop.
        let body = serde_json::to_string(&resources).map_err(|error| {
            tracing::error!(%error, "localization payload serialization failed");
            OperationError::new(Code::LocalizationReadFailed)
        })?;
        Ok(tauri::ipc::Response::new(body))
    })
    .await
}

#[tauri::command]
pub(crate) async fn invoke_settings_action(
    window: tauri::WebviewWindow,
    request: SettingsActionRequest
) -> Result<(), OperationError> {
    authorize_settings(&window)?;
    if !nanika_foundation::is_valid_extension_id(&request.extension_id)
        || request.action_id.is_empty()
        || request.action_id.len() > 128
    {
        return Err(OperationError::new(Code::ActionUnavailable));
    }
    let app = window.app_handle().clone();
    _run_op(Code::InvocationUnconfirmed, move || {
        app.state::<DesktopState>()
            .settings()
            .invoke_settings_action(request)
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_settings(
    window: tauri::WebviewWindow,
    request: SaveSettingsRequest
) -> Result<SettingsApplicationUpdate, nanika_host::ConfigurationSaveError> {
    authorize_settings(&window).map_err(nanika_host::ConfigurationSaveError::rejected)?;
    validate_settings_request(&request).map_err(nanika_host::ConfigurationSaveError::rejected)?;
    let app = window.app_handle().clone();
    let owner = app.clone();
    let (update, receipt, operation) = _run_blocking(
        || {
            nanika_host::ConfigurationSaveError::unconfirmed(OperationError::new(
                Code::ConfigurationUnconfirmed
            ))
        },
        move || {
            let progress_owner = owner.clone();
            owner
                .state::<DesktopState>()
                .settings()
                .save_settings(request, move |update| {
                    progress_owner
                        .state::<DesktopState>()
                        .settings()
                        .publish_application(update);
                })
        }
    )
    .await?;
    let completion = update.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = operation;
        let _ = app
            .state::<DesktopState>()
            .settings()
            .complete_settings_save(completion, receipt);
    });
    Ok(update)
}

#[tauri::command]
pub(crate) async fn pick_settings_directory(
    window: tauri::WebviewWindow,
    extension_id: String,
    key: String
) -> Result<Option<String>, OperationError> {
    authorize_settings(&window)?;
    _run_op(Code::DirectoryPickerFailed, move || {
        let app = window.app_handle();
        let desktop = app.state::<DesktopState>();
        {
            let _operation = desktop.begin_operation(OperationKind::FilePick)?;
            desktop
                .settings()
                .validate_directory_property(&extension_id, &key, false)?;
        }
        let Some(path) = _pick_directory(&window)? else {
            return Ok(None);
        };
        let _operation = desktop.begin_operation(OperationKind::FilePick)?;
        desktop
            .settings()
            .validate_directory_value(&extension_id, &key, false, &path)?;
        Ok(Some(path))
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_command_preference(
    window: tauri::WebviewWindow,
    request: SaveCommandPreferenceRequest
) -> Result<nanika_host::RuntimeExtensionCommand, OperationError> {
    authorize_settings(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::PreferencesSaveFailed, move || {
        app.state::<DesktopState>()
            .settings()
            .save_command_preference(request)
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_host_settings(
    window: tauri::WebviewWindow,
    request: HostSettingsChange
) -> Result<SettingsWriteResult<nanika_config::LauncherPreferences>, HostSettingsFailure> {
    authorize_settings(&window)?;
    let app = window.app_handle().clone();
    _run_blocking(
        || OperationError::new(Code::PreferencesUnconfirmed).into(),
        move || {
            let desktop = app.state::<DesktopState>();
            let _operation = desktop.begin_operation(OperationKind::HostSettings)?;
            app.state::<HostSettings>()
                .save(&app, request, |localization| {
                    desktop.publish_localization(localization);
                })
        }
    )
    .await
}

#[tauri::command]
pub(crate) fn set_shortcut_recording(
    window: tauri::WebviewWindow,
    recording: bool
) -> Result<bool, OperationError> {
    authorize_settings(&window)?;
    let desktop = window.state::<DesktopState>();
    let _operation = desktop.begin_operation(OperationKind::ShortcutRecording)?;
    // Focus loss after the pointer event ends recording normally.
    let recording = recording
        && window.is_visible().map_err(|error| {
            tracing::debug!(%error, "shortcut recording visibility query failed");
            OperationError::new(Code::ShortcutRecordingFailed)
        })?
        && window.is_focused().map_err(|error| {
            tracing::debug!(%error, "shortcut recording focus query failed");
            OperationError::new(Code::ShortcutRecordingFailed)
        })?;
    window
        .state::<HostSettings>()
        .recording
        .store(recording, std::sync::atomic::Ordering::Release);
    Ok(recording)
}

#[tauri::command]
pub(crate) async fn read_startup(
    window: tauri::WebviewWindow
) -> Result<nanika_platform::StartupStatus, OperationError> {
    authorize_settings(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::StartupReadFailed, move || {
        let desktop = app.state::<DesktopState>();
        let _operation = desktop.begin_operation(OperationKind::StartupRead)?;
        app.state::<HostSettings>().startup(None)
    })
    .await
}

#[tauri::command]
pub(crate) async fn set_startup(
    window: tauri::WebviewWindow,
    enabled: bool
) -> Result<nanika_platform::StartupStatus, OperationError> {
    authorize_settings(&window)?;
    let app = window.app_handle().clone();
    _run_op(Code::StartupWriteUnconfirmed, move || {
        let desktop = app.state::<DesktopState>();
        let _operation = desktop.begin_operation(OperationKind::StartupWrite)?;
        app.state::<HostSettings>().startup(Some(enabled))
    })
    .await
}

#[tauri::command]
pub(crate) async fn set_extension_enabled(
    window: tauri::WebviewWindow,
    extension_id: String,
    enabled: bool
) -> Result<(), nanika_host::LifecycleFailure> {
    authorize_settings(&window)?;
    let app = window.app_handle().clone();
    _run_blocking(
        || {
            nanika_host::LifecycleFailure::from(OperationError::new(
                Code::ExtensionLifecycleUnconfirmed
            ))
        },
        move || {
            app.state::<DesktopState>()
                .settings()
                .set_extension_enabled(&extension_id, enabled)
        }
    )
    .await
}

#[tauri::command]
pub(crate) async fn read_results(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    request: ReadResultsRequest
) -> Result<(), OperationError> {
    authorize_launcher(&window)?;
    state.launcher().read_results(request)
}

#[tauri::command]
pub(crate) fn read_keyboard_layout(
    window: tauri::WebviewWindow
) -> Result<std::collections::BTreeMap<String, String>, OperationError> {
    authorize_launcher(&window)?;
    Ok(nanika_platform::keyboard_layout_labels())
}

#[tauri::command]
pub(crate) async fn pick_composer_files(
    window: tauri::WebviewWindow,
    request: PickComposerFilesRequest
) -> Result<Vec<nanika_protocol::ConversationPromptPart>, OperationError> {
    authorize_launcher(&window)?;
    window
        .state::<DesktopState>()
        .launcher()
        .verify_composer_file_pick(&request)?;
    _run_op(Code::ViewOperationUnconfirmed, move || {
        use tauri_plugin_dialog::DialogExt;
        let state = window.state::<FilePicker>();
        let _guard = state
            .begin(window.label())
            .ok_or_else(|| OperationError::new(Code::OperationPending))?;
        if !_confirm_window_visible(&window) {
            return Ok(Vec::new());
        }
        let paths = window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|file| {
                file.into_path()
                    .map_err(|_| OperationError::new(Code::ViewInteractionUnavailable))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let parts = composer_files::validate_composer_files(paths)?;
        window
            .state::<DesktopState>()
            .launcher()
            .authorize_composer_files(&request, &parts)?;
        Ok(parts)
    })
    .await
}

static NEXT_SETTINGS_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static ACTIVE_LOCAL_FILE_OPENS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
const MAX_CONCURRENT_LOCAL_FILE_OPENS: usize = 2;

struct _LocalFileOpenSlot;

impl _LocalFileOpenSlot {
    fn acquire() -> Result<Self, OperationError> {
        use std::sync::atomic::Ordering;

        let mut current = ACTIVE_LOCAL_FILE_OPENS.load(Ordering::Acquire);
        loop {
            if current >= MAX_CONCURRENT_LOCAL_FILE_OPENS {
                return Err(OperationError::new(Code::OperationPending));
            }
            match ACTIVE_LOCAL_FILE_OPENS.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire
            ) {
                Ok(_) => return Ok(Self),
                Err(observed) => current = observed
            }
        }
    }
}

impl Drop for _LocalFileOpenSlot {
    fn drop(&mut self) {
        ACTIVE_LOCAL_FILE_OPENS.fetch_sub(1, std::sync::atomic::Ordering::Release);
    }
}

async fn _run_op<T: Send + 'static>(
    failure_code: Code,
    work: impl FnOnce() -> Result<T, OperationError> + Send + 'static
) -> Result<T, OperationError> {
    _run_blocking(|| OperationError::new(failure_code), work).await
}

async fn _run_blocking<T: Send + 'static, E: Send + 'static>(
    on_join_error: impl FnOnce() -> E,
    work: impl FnOnce() -> Result<T, E> + Send + 'static
) -> Result<T, E> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| {
            tracing::error!(%error, "blocking IPC task failed");
            on_join_error()
        })?
}

fn authorize_launcher(window: &tauri::WebviewWindow) -> Result<(), OperationError> {
    if window.label() == "launcher" && window.app_handle().get_webview_window("launcher").is_some()
    {
        Ok(())
    } else {
        Err(OperationError::new(Code::SessionUnavailable))
    }
}

fn authorize_onboarding(window: &tauri::WebviewWindow) -> Result<(), OperationError> {
    if window.label() == "onboarding"
        && window
            .app_handle()
            .get_webview_window("onboarding")
            .is_some()
    {
        Ok(())
    } else {
        Err(OperationError::new(Code::SessionUnavailable))
    }
}

fn authorize_settings(window: &tauri::WebviewWindow) -> Result<(), OperationError> {
    if window.label() == "settings" && window.app_handle().get_webview_window("settings").is_some()
    {
        Ok(())
    } else {
        Err(OperationError::new(Code::SessionUnavailable))
    }
}

fn _confirm_window_visible(window: &tauri::WebviewWindow) -> bool {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let check = window.clone();
    if window
        .run_on_main_thread(move || {
            let _ = sender.send(check.is_visible().unwrap_or(false));
        })
        .is_err()
    {
        return false;
    }
    receiver.recv().unwrap_or(false)
}

fn _pick_directory(window: &tauri::WebviewWindow) -> Result<Option<String>, OperationError> {
    use tauri_plugin_dialog::DialogExt;
    let app = window.app_handle();
    let state = app.state::<FilePicker>();
    let _picker = state
        .begin(window.label())
        .ok_or_else(|| OperationError::new(Code::OperationPending))?;
    if !_confirm_window_visible(window) {
        return Ok(None);
    }
    let locale = app.state::<HostSettings>().snapshot().localization.locale;
    let title = host_resources::format(locale, "native-add-folder", 128).map_err(|error| {
        tracing::error!(%error, "native folder picker title formatting failed");
        OperationError::new(Code::DirectoryPickerFailed)
    })?;
    let Some(selected) = app
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(|error| {
        tracing::warn!(%error, "selected folder path unsupported");
        OperationError::new(Code::DirectoryPathInvalid)
    })?;
    if !path.is_absolute() || !path.is_dir() {
        return Err(OperationError::new(Code::DirectoryUnavailable));
    }
    let path = path
        .into_os_string()
        .into_string()
        .map_err(|_| OperationError::new(Code::DirectoryPathInvalid))?;
    Ok(Some(path))
}
