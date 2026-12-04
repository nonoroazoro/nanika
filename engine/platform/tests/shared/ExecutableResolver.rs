#![cfg(target_os = "macos")]

#[path = "support/ShellLookupFixture.rs"]
mod shell_fixture;
use shell_fixture::ShellLookupFixture;

use nanika_platform::ExecutableResolver;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf}
};

fn _resolver(shell: Option<&str>) -> ExecutableResolver {
    ExecutableResolver {
        home: std::env::temp_dir(),
        shell: shell.map(PathBuf::from),
        search_path: "/bin:/usr/bin".into(),
        path_extensions: "".into()
    }
}

#[test]
fn override_never_falls_back_and_cancel_never_resolves() {
    let resolver = _resolver(None);
    assert_eq!(
        resolver
            .resolve(
                "sh",
                Some(Path::new("/nonexistent/nanika-override")),
                || false
            )
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    let result = resolver
        .resolve("sh", Some(Path::new("/bin/sh")), || false)
        .unwrap();
    assert_eq!(result.installations.len(), 1);
    assert_eq!(
        result.installations[0].candidate.launch_path,
        Path::new("/bin/sh")
    );
    assert_eq!(
        resolver.resolve("sh", None, || true).unwrap_err().kind(),
        ErrorKind::Interrupted
    );
}

#[test]
fn native_shell_lookup_selects_a_real_executable_and_preserves_path() {
    let fixture = ShellLookupFixture::new();
    for name in ["zsh", "bash"] {
        let shell = fixture.root.join(name);
        let mut resolver = _resolver(Some(shell.to_str().unwrap()));
        resolver.home = fixture.root.clone();
        let result = resolver.resolve("sh", None, || false).unwrap();
        assert!(
            result.diagnostics.is_empty(),
            "{name}: {:?}",
            result.diagnostics
        );
        assert!(!result.installations.is_empty());
        assert_eq!(
            result.installations[0].candidate.launch_path,
            fixture.root.join("bin/sh")
        );
        assert_eq!(
            std::env::split_paths(&result.installations[0].search_path).next(),
            Some(fixture.root.join("bin"))
        );
    }
}

#[test]
fn shell_failures_are_reported_while_path_discovery_remains_available() {
    let result = _resolver(Some("/nonexistent/zsh"))
        .resolve("sh", None, || false)
        .unwrap();
    assert_eq!(result.diagnostics.len(), 1);
    assert!(!result.installations.is_empty());
}

#[test]
#[ignore = "Requires a macOS account using zsh or bash; runs with isolated startup files."]
fn absent_shell_environment_uses_the_system_login_shell() {
    if let Some(home) = std::env::var_os("NANIKA_TEST_LOGIN_SHELL_HOME") {
        let home = PathBuf::from(home);
        let mut resolver = _resolver(None);
        resolver.home = home.clone();
        let result = resolver.resolve("sh", None, || false).unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert_eq!(
            result.installations[0].candidate.launch_path,
            home.join("bin/sh")
        );
        assert_eq!(
            std::env::split_paths(&result.installations[0].search_path).next(),
            Some(home.join("bin"))
        );
        return;
    }
    let fixture = ShellLookupFixture::new();
    // Isolate startup files in a child rather than changing process-global test environment.
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "absent_shell_environment_uses_the_system_login_shell",
            "--ignored",
            "--nocapture"
        ])
        .env("NANIKA_TEST_LOGIN_SHELL_HOME", &fixture.root)
        .env("ZDOTDIR", &fixture.root)
        .env_remove("SHELL");
    let output =
        nanika_platform::ProcessProbe::run(command, std::time::Duration::from_secs(10), || false)
            .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
