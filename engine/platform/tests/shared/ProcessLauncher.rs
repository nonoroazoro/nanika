use std::time::{Duration, Instant};

use nanika_platform::ProcessLauncher;
use nanika_protocol::LaunchDescriptor;

#[cfg(windows)]
#[test]
fn shortcut_launch_preserves_arguments_and_working_directory() {
    let root = std::env::temp_dir().join(format!("nanika shortcut 中文 {}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let marker = root.join("marker.txt");
    let _ = std::fs::remove_file(&marker);
    std::fs::write(
        root.join("record.cmd"),
        "@echo off\r\n>marker.txt echo %CD%\r\n"
    )
    .unwrap();
    let shortcut = root.join("Record.lnk");
    let script = r#"
$ErrorActionPreference = 'Stop'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:NANIKA_SHORTCUT_TEST_PATH)
$link.TargetPath = $env:ComSpec
$link.Arguments = '/d /c record.cmd'
$link.WorkingDirectory = $env:NANIKA_SHORTCUT_TEST_ROOT
$link.WindowStyle = 7
$link.Save()
"#;
    let setup = std::process::Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script
        ])
        .env("NANIKA_SHORTCUT_TEST_PATH", &shortcut)
        .env("NANIKA_SHORTCUT_TEST_ROOT", &root)
        .output()
        .unwrap();
    assert!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let launcher = ProcessLauncher::spawn().unwrap();
    launcher
        .launch(LaunchDescriptor::WindowsApplication {
            path: shortcut.to_string_lossy().into_owned()
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while marker.metadata().map_or(0, |metadata| metadata.len()) == 0 {
        assert!(
            Instant::now() < deadline,
            "shortcut command should complete"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // The command interpreter writes the active OEM encoding; an ASCII suffix verifies the chosen
    // working directory while the shortcut path itself exercises Unicode.
    let contents = std::fs::read(&marker).unwrap();
    assert!(
        String::from_utf8_lossy(&contents)
            .trim()
            .ends_with(&std::process::id().to_string())
    );
    drop(launcher);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn invalid_or_deleted_shortcuts_return_errors() {
    let launcher = ProcessLauncher::spawn().unwrap();
    for path in [
        "relative.lnk",
        "C:\\Windows\\not-an-application.txt",
        "C:\\bad\0.lnk"
    ] {
        assert!(
            launcher
                .launch(LaunchDescriptor::WindowsApplication {
                    path: path.to_owned()
                })
                .is_err()
        );
    }
    let missing = std::env::temp_dir().join(format!("nanika-missing-{}.lnk", std::process::id()));
    assert!(
        launcher
            .launch(LaunchDescriptor::WindowsApplication {
                path: missing.to_string_lossy().into_owned()
            })
            .is_err()
    );
}

#[cfg(windows)]
#[test]
fn native_application_accepts_canonical_executable_paths() {
    // No DLL or entry point is supplied, so the library launcher exits without an action.
    let program = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap())
        .join("System32/rundll32.exe")
        .canonicalize()
        .unwrap();
    ProcessLauncher::spawn()
        .unwrap()
        .launch(LaunchDescriptor::WindowsApplication {
            path: program.to_string_lossy().into_owned()
        })
        .unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn windows_application_is_explicitly_unsupported() {
    let launcher = ProcessLauncher::spawn().unwrap();
    let error = launcher
        .launch(LaunchDescriptor::WindowsApplication {
            path: "C:\\Example.lnk".to_owned()
        })
        .unwrap_err();
    assert!(error.to_string().contains("unsupported"));
}

#[test]
fn explicit_shell_launch_uses_the_platform_interpreter() {
    #[cfg(windows)]
    if std::env::var_os("NANIKA_SHELL_TEST_WORKFLOW").is_none() {
        // Cargo's Windows test Job can reject handoff. Exercise the interpreter
        // inside the same explicit workflow ownership used by the application.
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "explicit_shell_launch_uses_the_platform_interpreter"
            ])
            .env("NANIKA_SHELL_TEST_WORKFLOW", "1");
        nanika_platform::configure_process_command(&mut command);
        let mut child = command.spawn().unwrap();
        let tree = nanika_platform::ProcessTree::attach_workflow(&child).unwrap();
        let status = child.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !tree.is_empty(child.id()).unwrap() {
            assert!(Instant::now() < deadline, "shell workflow did not drain");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(status.success(), "shell workflow failed: {status}");
        return;
    }
    let marker = std::env::temp_dir().join(format!("nanika-launch-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&marker);
    let command = if cfg!(windows) {
        format!("echo nanika>\"{}\"", marker.display())
    } else {
        format!("printf nanika > '{}'", marker.display())
    };
    let launcher = ProcessLauncher::spawn().expect("launcher should start");
    launcher
        .launch(LaunchDescriptor::Shell {
            command,
            working_directory: None
        })
        .expect("shell command should launch");

    let deadline = Instant::now() + Duration::from_secs(10);
    while marker.metadata().map_or(0, |metadata| metadata.len()) == 0 {
        assert!(Instant::now() < deadline, "shell command should complete");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        std::fs::read_to_string(&marker)
            .expect("marker should read")
            .trim(),
        "nanika"
    );
    drop(launcher);
    let _ = std::fs::remove_file(marker);
}

#[test]
fn shutdown_drains_every_accepted_launch_response() {
    let service = nanika_platform::ProcessLauncher::spawn().unwrap();
    let receipts = (0..32)
        .map(|_| {
            service
                .submit(nanika_protocol::LaunchDescriptor::Program {
                    program: String::new(),
                    arguments: Default::default(),
                    working_directory: None
                })
                .unwrap()
        })
        .collect::<Vec<_>>();
    drop(service);
    for receipt in receipts {
        assert!(
            receipt
                .recv_timeout(std::time::Duration::from_secs(2))
                .expect("accepted launch must retain a concrete result")
                .is_err()
        );
    }
}

#[test]
fn packaged_activation_rejects_paths_commands_and_invalid_native_identities() {
    let launcher = nanika_platform::ProcessLauncher::spawn().unwrap();
    for id in [
        "",
        "C:\\Windows\\notepad.exe",
        "shell:AppsFolder",
        "app!",
        "app\0id",
        "app && command"
    ] {
        assert!(
            launcher
                .launch(
                    nanika_protocol::LaunchDescriptor::WindowsPackagedApplication {
                        app_user_model_id: id.into()
                    }
                )
                .is_err()
        );
    }
}

#[cfg(windows)]
#[test]
fn registered_activation_reports_native_rejection_without_an_error_dialog() {
    let launcher = nanika_platform::ProcessLauncher::spawn().unwrap();
    let error = launcher
        .launch(
            nanika_protocol::LaunchDescriptor::WindowsPackagedApplication {
                app_user_model_id: "Nanika.NotInstalled_0000000000000!App".into()
            }
        )
        .unwrap_err();
    assert!(
        !error.to_string().contains("invalid packaged application"),
        "the native activation manager must reject this well-formed, unregistered identity: {error}"
    );
}

#[test]
fn user_work_survives_workflow_shutdown() {
    _verify_handoff(true);
}

#[cfg(windows)]
#[test]
fn extension_containment_rejects_process_breakaway() {
    _verify_handoff(false);
}

#[test]
fn handoff_owner_fixture() {
    let Some(root) = std::env::var_os("NANIKA_HANDOFF_TEST_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let launcher = ProcessLauncher::spawn().unwrap();
    let result = launcher.launch(LaunchDescriptor::Program {
        program: std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        arguments: nanika_protocol::LaunchArguments::Structured {
            values: vec!["--exact".into(), "handoff_task_fixture".into()]
        },
        working_directory: None
    });
    std::fs::write(
        root.join("receipt"),
        if result.is_ok() {
            "accepted"
        } else {
            "rejected"
        }
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(15));
}

#[test]
fn handoff_task_fixture() {
    let Some(root) = std::env::var_os("NANIKA_HANDOFF_TEST_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    std::fs::write(root.join("ready"), "ready").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !root.join("continue").exists() {
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(root.join("completed"), "completed").unwrap();
}

fn _verify_handoff(workflow: bool) {
    use nanika_platform::{ProcessTree, configure_process_command};
    let root =
        std::env::temp_dir().join(format!("nanika-handoff-{}-{workflow}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "handoff_owner_fixture"])
        .env("NANIKA_HANDOFF_TEST_ROOT", &root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    configure_process_command(&mut command);
    let mut child = command.spawn().unwrap();
    let result = (|| -> Result<(), String> {
        let tree = if workflow {
            ProcessTree::attach_workflow(&child)
        } else {
            ProcessTree::attach_std(&child)
        }
        .map_err(|error| error.to_string())?;
        _wait_for_marker(&root.join("receipt"))?;
        let receipt =
            std::fs::read_to_string(root.join("receipt")).map_err(|error| error.to_string())?;
        if workflow {
            if receipt != "accepted" {
                return Err("workflow must permit user work handoff".into());
            }
            _wait_for_marker(&root.join("ready"))?;
            tree.terminate(child.id())
                .map_err(|error| error.to_string())?;
            child.wait().map_err(|error| error.to_string())?;
            std::fs::write(root.join("continue"), "continue").map_err(|error| error.to_string())?;
            _wait_for_marker(&root.join("completed"))?;
        } else {
            tree.terminate(child.id())
                .map_err(|error| error.to_string())?;
            if receipt != "rejected" {
                return Err("extension must not allow child breakaway".into());
            }
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(root);
    result.unwrap();
}

fn _wait_for_marker(path: &std::path::Path) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while path.metadata().map_or(0, |metadata| metadata.len()) == 0 {
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {}", path.display()));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
