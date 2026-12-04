#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

mod adapters;
#[path = "ApplicationSnapshot.rs"]
mod application_snapshot;
#[path = "LocalizationResourceRequest.rs"]
mod localization_resource_request;
use localization_resource_request::LocalizationResourceRequest;
#[path = "LocalizationReadPermit.rs"]
mod localization_read_permit;
use localization_read_permit::LocalizationReadPermit;
mod commands;
#[path = "LauncherLayout.rs"]
mod launcher_layout;
use launcher_layout::LauncherLayout;
#[path = "ConfigurationMenuRequest.rs"]
mod configuration_menu_request;
use configuration_menu_request::*;
#[path = "ConfigurationMenuOperation.rs"]
mod configuration_menu_operation;
use configuration_menu_operation::*;
#[path = "ReadResultsRequest.rs"]
mod read_results_request;
use read_results_request::*;
#[path = "ContextMenuRequest.rs"]
mod context_menu_request;
#[path = "LauncherRefresh.rs"]
mod launcher_refresh;
use context_menu_request::*;
#[path = "MenuTarget.rs"]
mod menu_target;
use menu_target::*;
#[path = "DesktopRuntime.rs"]
mod desktop_runtime;
#[path = "DesktopState.rs"]
mod desktop_state;
#[path = "ExtensionViewSnapshot.rs"]
mod extension_view_snapshot;
#[path = "IconProtocol.rs"]
mod icon_protocol;
#[path = "IconRequest.rs"]
mod icon_request;
#[path = "InvokeCandidateRequest.rs"]
mod invoke_candidate_request;
#[path = "PublishQueryRequest.rs"]
mod publish_query_request;
#[path = "ResourceProtocol.rs"]
mod resource_protocol;
#[path = "ResultIcon.rs"]
mod result_icon;
#[path = "RootSearchSnapshot.rs"]
mod root_search_snapshot;
#[path = "SearchDelivery.rs"]
mod search_delivery;
#[path = "SearchPhase.rs"]
mod search_phase;
#[path = "SearchResult.rs"]
mod search_result;
#[path = "SearchSession.rs"]
mod search_session;
use extension_view_snapshot::*;
#[path = "NavigationSnapshot.rs"]
mod navigation_snapshot;
use navigation_snapshot::*;
#[path = "NavigationState.rs"]
mod navigation_state;
use navigation_state::*;
#[path = "ConversationAdmission.rs"]
mod conversation_admission;
use conversation_admission::ConversationAdmission;
#[path = "ConversationInputSnapshot.rs"]
mod conversation_input_snapshot;
use conversation_input_snapshot::ConversationInputSnapshot;
#[path = "ComposerDropEvent.rs"]
mod composer_drop_event;
use composer_drop_event::ComposerDropEvent;
#[path = "PickComposerFilesRequest.rs"]
mod pick_composer_files_request;
use pick_composer_files_request::PickComposerFilesRequest;
#[cfg(test)]
#[path = "../../../../engine/extension-protocol/tests/fixtures/conversation.rs"]
mod conversation_fixture;
#[path = "ViewEventRequest.rs"]
mod view_event_request;
use view_event_request::*;
#[path = "ReadTextRequest.rs"]
mod read_text_request;
use read_text_request::*;
#[path = "ViewEventReceipt.rs"]
mod view_event_receipt;
use view_event_receipt::*;
#[path = "ViewInvalidationDelivery.rs"]
mod view_invalidation_delivery;
use view_invalidation_delivery::*;
#[path = "HostPreferencesState.rs"]
mod host_preferences_state;
mod host_resources;
#[path = "LanguageRefresh.rs"]
mod language_refresh;
#[path = "NativeLocalization.rs"]
mod native_localization;
use native_localization::NativeLocalization;
#[path = "HostSettings.rs"]
mod host_settings;
#[path = "NativeLocalizationState.rs"]
mod native_localization_state;
use host_preferences_state::HostPreferencesState;
mod settings;
#[path = "SettingsNavigation.rs"]
mod settings_navigation;
use settings_navigation::*;
#[path = "SettingsActionRequest.rs"]
mod settings_action_request;
use settings_action_request::*;
#[path = "FilePicker.rs"]
mod file_picker;
use file_picker::FilePicker;
#[path = "FilePickerGuard.rs"]
mod file_picker_guard;
use file_picker_guard::FilePickerGuard;
#[path = "SettingsWindow.rs"]
mod settings_window;
use settings_window::*;
#[path = "SettingsWindowAction.rs"]
mod settings_window_action;
use settings_window_action::*;
#[path = "SettingsOperationError.rs"]
mod settings_operation_error;
#[path = "SettingsSnapshot.rs"]
mod settings_snapshot;
use settings_operation_error::SettingsOperationError;
#[cfg(target_os = "macos")]
mod application_menu;
#[path = "LauncherVisibilityAction.rs"]
mod launcher_visibility_action;
mod quit;
mod tray;
mod window;
use launcher_visibility_action::LauncherVisibilityAction;
use settings_snapshot::*;

use application_snapshot::*;
use commands::*;
use desktop_runtime::*;
use desktop_state::*;
use invoke_candidate_request::*;
use publish_query_request::*;
use root_search_snapshot::*;
use search_delivery::*;
use search_phase::*;
use search_result::*;
use search_session::*;
use window::*;

#[cfg(test)]
#[path = "../tests/IconProtocol.rs"]
mod icon_protocol_tests;
#[cfg(test)]
#[path = "../tests/NavigationState.rs"]
mod navigation_state_tests;
#[cfg(test)]
#[path = "../tests/SearchDelivery.rs"]
mod search_delivery_tests;

#[cfg(target_os = "macos")]
const DEFAULT_HOTKEY: &str = "Ctrl+Space";
#[cfg(target_os = "windows")]
const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";

/// Reads the actual native menu labels for the isolated E2E runner.
#[cfg(feature = "e2e")]
pub fn native_tray_labels(app: &tauri::AppHandle) -> tauri::Result<[String; 2]> {
    app.state::<NativeLocalization>().labels()
}

/// Lets isolated E2E cleanup settle its own work before requesting app exit.
#[cfg(feature = "e2e")]
pub fn native_background_work(app: &tauri::AppHandle) -> bool {
    app.state::<DesktopState>().has_background_work()
}

/// The isolated runner owns its test work, including cancellation after owner
/// loss. Settle that runtime before exit so cleanup cannot prompt the desktop user.
#[cfg(feature = "e2e")]
pub fn close_owned_test(app: &tauri::AppHandle, exit_code: i32) {
    app.state::<DesktopState>().shutdown();
    app.exit(exit_code);
}

pub fn run() -> Result<(), String> {
    let paths = nanika_storage::NanikaPaths::discover()
        .ok_or_else(|| "Nanika could not resolve its data directories".to_owned())?;
    run_with(paths, tauri::Builder::default(), context())
}

/// Embedded product assets, permissions and window configuration.
pub fn context() -> tauri::Context<tauri::Wry> {
    tauri::tauri_build_context!()
}

/// Runs the product shell with caller-owned storage and native integration.
pub fn run_with(
    paths: nanika_storage::NanikaPaths,
    builder: tauri::Builder<tauri::Wry>,
    mut context: tauri::Context<tauri::Wry>
) -> Result<(), String> {
    let identity = context.config().identifier.as_str();
    let instance = match nanika_platform::acquire_instance(identity, paths.app_data_root())
        .map_err(|error| error.to_string())?
    {
        nanika_platform::InstanceRole::Primary(instance) => instance,
        nanika_platform::InstanceRole::Secondary => {
            // Development and debug QA must never activate another build.
            if cfg!(debug_assertions)
                || std::env::var("NANIKA_DEV_REQUIRE_PRIMARY").as_deref() == Ok("1")
            {
                return Err(
                    "Another Nanika instance is running; stop it before starting the development build."
                        .to_owned(),
                );
            }
            nanika_platform::signal_activate(identity, paths.app_data_root(), None)
                .map_err(|error| error.to_string())?;
            return Ok(());
        }
    };
    let mut instance = instance;
    let events = instance.take_events().map_err(|error| error.to_string())?;
    let diagnostics = nanika_host::Diagnostics::initialize(&paths.app_data_root().join("logs"))?;
    let host_settings = host_settings::HostSettings::open(&paths)?;
    let localization = host_settings.snapshot().localization;
    host_resources::resources()?;
    let icon_protocol = std::sync::Arc::new(icon_protocol::IconProtocol::spawn(
        paths.cache_root().to_path_buf(),
        paths.extension_data_dir().to_path_buf()
    )?);

    adapters::configure_windows(context.config_mut());

    builder
        .manage(SettingsWindow::default())
        .manage(FilePicker::default())
        .manage(LauncherLayout::default())
        .manage(host_settings)
        .manage(std::sync::Arc::clone(&icon_protocol))
        .register_asynchronous_uri_scheme_protocol(
            "nanika-icon",
            move |context, request, responder| {
                icon_protocol.respond(context.webview_label(), request, responder);
            }
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("nanika-navigation-guard")
                .on_navigation(|_webview, url| _allow_webview_navigation(url))
                .build()
        )
        .manage(DesktopState::new(instance, diagnostics, localization)?)
        .invoke_handler(tauri::generate_handler![
            dismiss_launcher,
            read_context_menu,
            read_keyboard_layout,
            pick_composer_files,
            read_configuration_menu,
            invoke_configuration_menu,
            invoke_context_menu,
            acknowledge_search,
            close_session,
            invoke_candidate,
            open_session,
            publish_query,
            read_results,
            read_text,
            view_event,
            open_settings,
            read_settings,
            read_localization_resources,
            read_startup_diagnostic,
            search_settings,
            acknowledge_settings_delivery,
            settings_ready,
            settings_window_action,
            save_settings,
            invoke_settings_action,
            set_extension_enabled,
            pick_settings_directory,
            save_host_settings,
            set_shortcut_recording,
            read_startup,
            set_startup,
        ])
        .on_window_event(handle_window_event)
        .setup(move |app| {
            app.state::<DesktopState>()
                .attach_shell(app.handle().clone());
            tray::install(app.handle())?;
            app.state::<NativeLocalization>().apply(
                app.handle(),
                app.state::<host_settings::HostSettings>()
                    .snapshot()
                    .localization
            )?;
            let refresh_app = app.handle().clone();
            let mut refresh = language_refresh::LanguageRefresh::spawn(move || {
                if let Err(error) = refresh_app
                    .state::<host_settings::HostSettings>()
                    .refresh_language(&refresh_app)
                {
                    tracing::error!(%error, "system language refresh failed");
                }
            })?;
            refresh.observe_system()?;
            app.state::<DesktopState>().set_language_refresh(refresh);
            let runtime_handle = app.handle().clone();
            let runtime_paths = paths.clone();
            let runtime_resources = app.path().resource_dir()?.join("extensions");
            let initializer = std::thread::Builder::new()
                .name("nanika-runtime-initializer".to_owned())
                .spawn(move || {
                    match nanika_host::RuntimeService::start(
                        &runtime_paths,
                        nanika_builtin_inventory::MANIFESTS,
                        &runtime_resources
                    ) {
                        Ok(runtime) => {
                            runtime_handle
                                .state::<std::sync::Arc<icon_protocol::IconProtocol>>()
                                .set_packages(runtime.extension_resource_roots());
                            for diagnostic in runtime.startup_diagnostics() {
                                tracing::warn!(
                                    extension_id = diagnostic.extension_id,
                                    error = %diagnostic.error,
                                    "runtime capability unavailable"
                                );
                            }
                            if let Err(error) = runtime_handle
                                .state::<DesktopState>()
                                .install_runtime(runtime)
                            {
                                runtime_handle.state::<DesktopState>().fail_startup(error);
                            } else if let Err(error) = settings::prepare_settings(&runtime_handle) {
                                tracing::error!(%error, "settings window preparation failed");
                            }
                        }
                        Err(error) => {
                            runtime_handle.state::<DesktopState>().fail_startup(error);
                        }
                    }
                })?;
            app.state::<DesktopState>().set_initializer(initializer);
            let preferences = app.state::<host_settings::HostSettings>().current();
            app.set_theme(host_settings::native_theme(preferences.theme));
            host_settings::register(app.handle(), &preferences.launcher_shortcut)?;
            let handle = app.handle().clone();
            let instance_bridge = std::thread::Builder::new()
                .name("nanika-instance-bridge".to_owned())
                .spawn(move || {
                    while let Ok(event) = events.recv() {
                        if event == nanika_platform::PlatformEvent::Open
                            && let Err(error) =
                                request_launcher_visibility(&handle, LauncherVisibilityAction::Show)
                        {
                            tracing::error!(%error, "instance activation could not show launcher");
                        }
                    }
                })?;
            app.state::<DesktopState>()
                .set_instance_bridge(instance_bridge);
            Ok(())
        })
        .build(context)
        .map_err(|error| error.to_string())?
        .run({
            let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            move |app, event| {
                if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                    if stopped.load(std::sync::atomic::Ordering::Acquire) {
                        return;
                    }
                    api.prevent_exit();
                    if stopping.swap(true, std::sync::atomic::Ordering::AcqRel) {
                        return;
                    }
                    let stopping = std::sync::Arc::clone(&stopping);
                    let app = app.clone();
                    let stopped = std::sync::Arc::clone(&stopped);
                    tauri::async_runtime::spawn_blocking(move || {
                        if !app
                            .state::<DesktopState>()
                            .prepare_quit(|| quit::confirm(&app))
                        {
                            stopping.store(false, std::sync::atomic::Ordering::Release);
                            return;
                        }
                        app.state::<std::sync::Arc<icon_protocol::IconProtocol>>()
                            .shutdown();
                        app.state::<DesktopState>().shutdown();
                        app.state::<host_settings::HostSettings>().shutdown();
                        stopped.store(true, std::sync::atomic::Ordering::Release);
                        app.exit(code.unwrap_or(0));
                    });
                }
            }
        });
    Ok(())
}

#[path = "SettingsWriteResult.rs"]
mod settings_write_result;
pub(crate) use settings_write_result::*;
#[path = "HostSettingsFailure.rs"]
mod host_settings_failure;
pub(crate) use host_settings_failure::*;
#[path = "HostSettingsChange.rs"]
mod host_settings_change;
pub(crate) use host_settings_change::*;

#[path = "SettingsApplications.rs"]
mod settings_applications;
pub(crate) use settings_applications::*;
#[cfg(test)]
#[path = "../tests/SettingsApplications.rs"]
mod settings_applications_tests;

#[cfg(test)]
#[path = "../tests/SettingsSnapshot.rs"]
mod settings_snapshot_tests;

#[path = "ExtensionLifecycle.rs"]
mod extension_lifecycle;
use extension_lifecycle::ExtensionLifecycle;

mod general_settings;
#[path = "GeneralSettingsField.rs"]
mod general_settings_field;
pub(crate) use general_settings_field::GeneralSettingsField;
#[path = "GeneralSettingsFieldKey.rs"]
mod general_settings_field_key;
pub(crate) use general_settings_field_key::GeneralSettingsFieldKey;
#[path = "GeneralSettingsSection.rs"]
mod general_settings_section;
pub(crate) use general_settings_section::GeneralSettingsSection;
#[path = "SettingsSearchTarget.rs"]
mod settings_search_target;
pub(crate) use settings_search_target::SettingsSearchTarget;
#[path = "SettingsSearchEntry.rs"]
mod settings_search_entry;
pub(crate) use settings_search_entry::SettingsSearchEntry;
#[path = "SettingsSearchCatalog.rs"]
mod settings_search_catalog;
pub(crate) use settings_search_catalog::SettingsSearchCatalog;
#[cfg(test)]
#[path = "../tests/SettingsSearchCatalog.rs"]
mod settings_search_catalog_tests;

#[cfg(all(test, feature = "typescript"))]
mod bindings;

#[path = "TextInvalidationNotice.rs"]
mod text_invalidation_notice;

fn _allow_webview_navigation(url: &tauri::Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    if url.scheme() == "tauri" && url.host_str() == Some("localhost") {
        return true;
    }
    if matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost") {
        return true;
    }
    if cfg!(debug_assertions)
        && url.scheme() == "http"
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
        && url.port() == Some(1420)
    {
        return true;
    }
    false
}

#[cfg(test)]
mod navigation_guard_tests {
    use super::_allow_webview_navigation;

    #[test]
    fn webview_navigation_blocks_external_and_file_urls() {
        assert!(_allow_webview_navigation(
            &tauri::Url::parse("tauri://localhost/index.html").unwrap()
        ));
        assert!(_allow_webview_navigation(
            &tauri::Url::parse("http://tauri.localhost/index.html").unwrap()
        ));
        assert!(_allow_webview_navigation(
            &tauri::Url::parse("about:blank").unwrap()
        ));
        for blocked in [
            "https://example.com/",
            "http://example.com/",
            "file:///etc/hosts",
            "mailto:user@example.com",
            "javascript:alert(1)"
        ] {
            assert!(
                !_allow_webview_navigation(&tauri::Url::parse(blocked).unwrap()),
                "must block {blocked}"
            );
        }
    }
}
use text_invalidation_notice::TextInvalidationNotice;

#[path = "ResizeSpring.rs"]
mod resize_spring;
mod window_transition;
