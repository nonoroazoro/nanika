use std::io::{Read, Write};
use std::path::PathBuf;

mod application_names;
mod clipboard;
#[allow(unsafe_code)]
mod ime;
#[allow(unsafe_code)]
mod input;
mod lifecycle;
mod markdown_provider;
#[allow(unsafe_code)]
mod native_dialog;

fn main() -> std::process::ExitCode {
    match _run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn _run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command] if command == "--version" => {
            println!("codex-cli 0.0.0");
            Ok(())
        },
        [command, ..] if command == "app-server" => markdown_provider::run(),
        #[cfg(target_os = "macos")]
        [command, action] if command == "quit-notification" => {
            println!("{}", native_dialog::quit_notification(action)?);
            Ok(())
        },
        #[cfg(target_os = "windows")]
        [command, pid] if command == "modal" => {
            println!("{}", native_dialog::modal_is_open(pid.parse()?)?);
            Ok(())
        },
        [command] if command == "foreground" => {
            println!("{}", serde_json::to_string(&input::foreground_pid())?);
            Ok(())
        },
        #[cfg(target_os = "windows")]
        [command, pid] if command == "picker" || command == "cancel-picker" => {
            println!("{}", native_dialog::query_process(pid.parse()?, command == "cancel-picker")?);
            Ok(())
        },
        [command, pid] if command == "ime" => ime::run(pid.parse()?).map_err(Into::into),
        [command, value] if command == "clipboard" => clipboard::run(value).map_err(Into::into),
        [command, key, target @ ..] if command == "key" && target.len() <= 1 => {
            let expected_pid = target.first().map(|pid| pid.parse()).transpose()?;
            let keys = input::press(key, expected_pid)?;
            println!("posted");
            std::io::stdout().flush()?;
            let mut byte = [0];
            if std::io::stdin().read(&mut byte)? != 0 {
                return Err("Expected EOF after native input acknowledgement".into());
            }
            // The UI can react to key-down before the OS has delivered the chord's releases.
            input::wait_for_release(&keys)?;
            Ok(())
        },
        [command, directory, identity, pid] if command == "activate" => {
            let directory = PathBuf::from(directory);
            let directory = directory.canonicalize().unwrap_or(directory);
            nanika_platform::signal_activate(
                identity,
                nanika_storage::NanikaPaths::from_home(&directory).runtime_root(),
                Some(pid.parse()?)
            )?;
            Ok(())
        }
        [command, directory, identity, port] if command == "run" || command == "restart" => {
            _launch(PathBuf::from(directory), identity, port.parse()?, command == "restart")
        }
        _ => Err("Usage: nanika-e2e <run|restart|activate> <directory> <identity> <port|pid>, nanika-e2e foreground, nanika-e2e key <launcher|settings|switch-app|escape|enter|primary-enter|down|up|n|i>, nanika-e2e clipboard <marker>, or nanika-e2e ime <pid>".into())
    }
}

fn _launch(
    directory: PathBuf,
    identity: &str,
    port: u16,
    restart: bool
) -> Result<(), Box<dyn std::error::Error>> {
    if !identity.starts_with("app.nanika.e2e.") || port == 0 {
        return Err("Expected a test instance identity and a nonzero driver port".into());
    }
    if restart {
        // Only the owning runner can reuse this explicitly identified test state.
        if std::fs::read_to_string(directory.join("e2e-owner"))? != identity {
            return Err("Refusing to restart a different test instance".into());
        }
    } else {
        // Refuse existing state instead of risking another session's data.
        std::fs::create_dir(&directory)?;
        std::fs::write(directory.join("e2e-owner"), identity)?;
    }
    let directory = directory.canonicalize()?;
    let languages = nanika_platform::preferred_ui_languages();
    std::fs::write(
        directory.join("system-language.json"),
        serde_json::to_vec(&serde_json::json!({
            "languages": languages,
            "locale": nanika_localization::LanguagePreference::System.resolve(languages.as_deref(), None)
        }))?
    )?;
    let paths = nanika_storage::NanikaPaths::from_home(&directory);
    let store = nanika_config::ConfigStore::open(paths.config_root(), paths.config_backups_dir())?;
    let mut preferences = nanika_config::LauncherPreferences::load(&store, "Alt+F9")?;
    preferences.launcher_shortcut = "Alt+F9".into();
    preferences.language = nanika_localization::LanguagePreference::English;
    preferences.save(&store)?;
    if !restart {
        application_names::seed(&directory, &store)?;
    }
    let codex_fixture = std::env::var("NANIKA_E2E_CODEX");
    if !restart && matches!(codex_fixture.as_deref(), Ok("1" | "setup" | "markdown")) {
        let workspace = directory.join("codex-workspace");
        std::fs::create_dir(&workspace)?;
        std::fs::write(workspace.join("fixture.txt"), "NANIKA_UI_READ_7193\n")?;
        if codex_fixture.as_deref() == Ok("markdown") {
            let origin = std::env::var("NANIKA_E2E_MARKDOWN_ORIGIN")?;
            std::fs::write(
                workspace.join("markdown-fixture.md"),
                include_str!("../../frontend/verification/markdown/coverage.md")
                    .replace("__ASSET_ORIGIN__", &origin)
            )?;
        }

        store.save(
            store.extension_configuration_file("com.nanika.chat")?,
            &nanika_config::ExtensionConfigurationFile::new(
                [
                    (
                        "chat.directory".into(),
                        if codex_fixture.as_deref() == Ok("setup") {
                            serde_json::json!([])
                        } else {
                            serde_json::json!([workspace])
                        }
                    ),
                    (
                        "chat.codex.executable".into(),
                        if codex_fixture.as_deref() == Ok("markdown") {
                            serde_json::json!(std::env::current_exe()?)
                        } else {
                            serde_json::json!("codex")
                        }
                    ),
                    ("chat.claude.enabled".into(), false.into()),
                    ("chat.antigravity.enabled".into(), false.into())
                ]
                .into()
            )
        )?;
    }
    let mut context = nanika_desktop::context();
    context.config_mut().identifier = identity.to_owned();
    for window in &mut context.config_mut().app.windows {
        window.incognito = true;
        window.data_directory = Some(directory.join("webview").join(&window.label));
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_wdio_webdriver::init_with_port(port))
        .plugin(lifecycle::plugin(directory));
    nanika_desktop::run_with(paths, builder, context).map_err(Into::into)
}
