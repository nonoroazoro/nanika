use std::sync::Arc;
use tauri::Manager;

mod adapters;
mod ipc;
mod launcher;
mod localization;
mod settings;
mod window;
mod worker;

#[path = "DesktopState.rs"]
mod desktop_state;
#[path = "OperationGuard.rs"]
mod operation_guard;
#[path = "OperationKind.rs"]
mod operation_kind;
#[path = "ResourceProtocol.rs"]
pub(crate) mod resource_protocol;
#[path = "ShellLifecycle.rs"]
mod shell_lifecycle;

#[cfg(all(test, feature = "typescript"))]
mod bindings;

#[cfg(test)]
#[path = "../../../../engine/extension-protocol/tests/fixtures/conversation.rs"]
pub(crate) mod conversation_fixture;

use desktop_state::DesktopState;
use localization::{NativeLocalization, host_resources};
use operation_guard::OperationGuard;
use operation_kind::OperationKind;
use settings::{HostSettings, native_theme};
use shell_lifecycle::ShellLifecycle;
use window::{
    FilePicker, IconProtocol, LauncherLayout, LauncherVisibilityAction, SettingsWindow,
    settings_window, tray, window_control
};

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
    _shutdown_shell(app);
    app.exit(exit_code);
}

pub fn run(background: bool) -> Result<(), String> {
    nanika_platform::suppress_implicit_os_state();
    let paths = nanika_storage::NanikaPaths::discover()
        .ok_or_else(|| "Nanika could not resolve its data directories".to_owned())?;
    _run_with(
        paths,
        tauri::Builder::default(),
        context(),
        background,
        true
    )
}

/// Embedded product assets, permissions and window configuration.
pub fn context() -> tauri::Context<tauri::Wry> {
    tauri::tauri_build_context!()
}

/// Isolated E2E instances use Rust activation and never reserve a desktop shortcut at startup.
#[cfg(feature = "e2e")]
pub fn run_e2e(
    paths: nanika_storage::NanikaPaths,
    builder: tauri::Builder<tauri::Wry>,
    context: tauri::Context<tauri::Wry>
) -> Result<(), String> {
    _run_with(paths, builder, context, false, false)
}

fn _run_with(
    paths: nanika_storage::NanikaPaths,
    builder: tauri::Builder<tauri::Wry>,
    mut context: tauri::Context<tauri::Wry>,
    background: bool,
    register_shortcut: bool
) -> Result<(), String> {
    let identity = context.config().identifier.as_str();
    let instance = match nanika_platform::acquire_instance(identity, paths.runtime_root())
        .map_err(|error| error.to_string())?
    {
        nanika_platform::InstanceRole::Primary(instance) => instance,
        nanika_platform::InstanceRole::Secondary => {
            // Development and debug QA must never activate another build.
            if cfg!(debug_assertions) {
                return Err(
                    "Another Nanika instance is running; stop it before starting the development build."
                        .to_owned(),
                );
            }
            if !background {
                nanika_platform::signal_activate(identity, paths.runtime_root(), None)
                    .map_err(|error| error.to_string())?;
            }
            return Ok(());
        }
    };
    let mut instance = instance;
    let events = instance.take_events().map_err(|error| error.to_string())?;
    let host_settings = HostSettings::open(
        &paths,
        Arc::new(|app, recording| {
            if recording {
                app.state::<DesktopState>().settings().shortcut_recorded();
                return;
            }
            if let Err(error) =
                window_control::request_launcher_visibility(app, LauncherVisibilityAction::Toggle)
            {
                tracing::error!(%error, "global shortcut could not toggle launcher");
            }
        })
    )?;
    let initial_settings = host_settings.snapshot();
    let needs_onboarding = register_shortcut && initial_settings.needs_shortcut_setup();
    // Defer creating ~/.nanika directories until first-run onboarding is explicitly accepted.
    let diagnostics = if needs_onboarding {
        None
    } else {
        Some(nanika_host::Diagnostics::initialize(paths.logs_root())?)
    };
    let localization = initial_settings.localization;
    host_resources::resources()?;
    let icon_protocol = Arc::new(IconProtocol::spawn(
        paths.cache_root().to_path_buf(),
        paths.extension_data_dir().to_path_buf()
    )?);

    let onboarding_webview_dir = _ephemeral_onboarding_webview_dir(needs_onboarding);
    adapters::configure_windows(
        context.config_mut(),
        paths.cache_root(),
        onboarding_webview_dir.as_deref()
    );

    builder
        .manage(SettingsWindow::default())
        .manage(FilePicker::default())
        .manage(LauncherLayout::default())
        .manage(host_settings)
        .manage(Arc::clone(&icon_protocol))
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
        .manage(DesktopState::new(
            paths.clone(),
            instance,
            diagnostics,
            localization,
            !needs_onboarding,
            onboarding_webview_dir
        )?)
        .invoke_handler(ipc::invoke_handler())
        .on_window_event(window_control::handle_window_event)
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let dismiss_handle = app.handle().clone();
            app.state::<DesktopState>()
                .attach_dismiss(Arc::new(move || {
                    window_control::request_launcher_visibility(
                        &dismiss_handle,
                        LauncherVisibilityAction::Dismiss
                    )
                }));
            _tray_and_launcher_setup(app.handle(), needs_onboarding, register_shortcut)?;
            let desktop_handle = app.handle().clone();
            app.state::<HostSettings>().install_language_refresh(
                app.handle().clone(),
                Arc::new(move |snapshot| {
                    desktop_handle
                        .state::<DesktopState>()
                        .publish_localization(snapshot);
                })
            )?;
            let initial = app.state::<HostSettings>().snapshot();
            app.set_theme(native_theme(initial.preferences.theme));
            let initializer = if needs_onboarding {
                let onboarding_handle = app.handle().clone();
                std::thread::Builder::new()
                    .name("nanika-onboarding-prepare".to_owned())
                    .spawn(move || {
                        if let Err(error) = window::onboarding::prepare(&onboarding_handle) {
                            nanika_platform::report_fatal_error(&error);
                            onboarding_handle.exit(1);
                        }
                    })?
            } else {
                spawn_runtime_initializer(app.handle(), paths.clone())
                    .map_err(std::io::Error::other)?
            };
            app.state::<DesktopState>().set_initializer(initializer);
            let handle = app.handle().clone();
            let instance_bridge = std::thread::Builder::new()
                .name("nanika-instance-bridge".to_owned())
                .spawn(move || {
                    while let Ok(event) = events.recv() {
                        if event == nanika_platform::PlatformEvent::Open
                            && let Err(error) = window_control::request_launcher_visibility(
                                &handle,
                                LauncherVisibilityAction::Show
                            )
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
        .run(move |app, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                let desktop = app.state::<DesktopState>();
                if desktop.is_shutdown_complete() {
                    return;
                }
                api.prevent_exit();
                if !desktop.try_begin_exit() {
                    return;
                }
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    struct _ExitGuard(tauri::AppHandle);
                    impl Drop for _ExitGuard {
                        fn drop(&mut self) {
                            self.0.state::<DesktopState>().finish_exit();
                        }
                    }
                    let _guard = _ExitGuard(app.clone());
                    if !app
                        .state::<DesktopState>()
                        .prepare_quit(|| window::quit::confirm(&app))
                    {
                        return;
                    }
                    _shutdown_shell(&app);
                    app.exit(code.unwrap_or(0));
                });
            }
            tauri::RunEvent::Exit => {
                let aborted_onboarding = app
                    .state::<HostSettings>()
                    .snapshot()
                    .needs_shortcut_setup();
                app.state::<DesktopState>()
                    .cleanup_on_exit(aborted_onboarding);
            }
            _ => {}
        });
    Ok(())
}

pub(crate) fn install_tray_and_localization(app: &tauri::AppHandle) -> Result<(), String> {
    tray::install(app).map_err(|error| error.to_string())?;
    app.state::<NativeLocalization>()
        .apply(app, app.state::<HostSettings>().snapshot().localization)
}

pub(crate) fn ensure_launcher_window(app: &tauri::AppHandle) -> Result<(), String> {
    if app.get_webview_window("launcher").is_some() {
        return Ok(());
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|config| config.label == "launcher")
        .ok_or("Launcher window configuration is missing.")?;
    tauri::WebviewWindowBuilder::from_config(app, config)
        .map_err(|error| error.to_string())?
        .focused(false)
        .build()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(crate) fn spawn_runtime_initializer(
    app: &tauri::AppHandle,
    runtime_paths: nanika_storage::NanikaPaths
) -> Result<std::thread::JoinHandle<()>, String> {
    let runtime_handle = app.clone();
    let runtime_resources = app
        .path()
        .resource_dir()
        .map_err(|error| error.to_string())?
        .join("extensions");
    std::thread::Builder::new()
        .name("nanika-runtime-initializer".to_owned())
        .spawn(move || {
            match nanika_host::RuntimeService::start(
                &runtime_paths,
                nanika_builtin_inventory::MANIFESTS,
                &runtime_resources
            ) {
                Ok(runtime) => {
                    let resource_roots = runtime.extension_resource_roots();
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
                    } else {
                        runtime_handle
                            .state::<Arc<IconProtocol>>()
                            .set_packages(resource_roots);
                        if let Err(error) = settings_window::prepare_settings(&runtime_handle) {
                            tracing::error!(%error, "startup window preparation failed");
                        }
                    }
                }
                Err(error) => {
                    runtime_handle.state::<DesktopState>().fail_startup(error);
                }
            }
        })
        .map_err(|error| error.to_string())
}

fn _tray_and_launcher_setup(
    app: &tauri::AppHandle,
    needs_onboarding: bool,
    register_shortcut: bool
) -> Result<(), Box<dyn std::error::Error>> {
    tray::prepare_menus(app)?;
    if needs_onboarding {
        return Ok(());
    }
    install_tray_and_localization(app)?;
    if register_shortcut {
        app.state::<HostSettings>()
            .initialize_shortcut(|value| HostSettings::register_shortcut(app, value));
    }
    ensure_launcher_window(app)?;
    Ok(())
}

fn _ephemeral_onboarding_webview_dir(needs_onboarding: bool) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    if needs_onboarding {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        return Some(std::env::temp_dir().join(format!(
            "nanika-onboarding-{}-{timestamp}",
            std::process::id()
        )));
    }
    #[cfg(not(target_os = "windows"))]
    let _ = needs_onboarding;
    None
}

fn _shutdown_shell(app: &tauri::AppHandle) {
    let desktop = app.state::<DesktopState>();
    if !desktop.shutdown_with(|| {
        app.state::<Arc<IconProtocol>>().shutdown();
        app.state::<HostSettings>().shutdown();
    }) {
        desktop.wait_shutdown_complete();
    }
}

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
