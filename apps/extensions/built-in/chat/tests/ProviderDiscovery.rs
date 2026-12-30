#![cfg(target_os = "macos")]

use std::path::PathBuf;

use nanika_extension_chat::{
    ChatConfig, Provider, ProviderDetection, ProviderDiscovery, ProviderSettings
};
use nanika_platform::ExecutableResolver;

#[path = "support/DiscoveryFixture.rs"]
mod fixture;
use fixture::DiscoveryFixture;

#[test]
fn three_provider_contracts_keep_path_and_environment_without_claiming_authentication() {
    let fixture = DiscoveryFixture::new();
    for (provider, version, help, expected) in [
        (Provider::Codex, "codex-cli 0.99.0", "", "0.99.0"),
        (Provider::Claude, "2.1.0 (Claude Code)", "", "2.1.0"),
        (
            Provider::Antigravity,
            "1.5.26",
            "Usage of agy:\n\nAvailable subcommands:\n  acp             Start the Agent Client Protocol (ACP) stdio server\n",
            "1.5.26"
        )
    ] {
        let path = fixture.executable(
            &format!("{} CLI 工具", provider.executable_name()),
            version,
            help
        );
        let result = fixture
            .discovery()
            .detect(
                &ProviderSettings {
                    provider,
                    enabled: true,
                    executable: Some(path.clone()),
                    proxy: None
                },
                || false
            )
            .unwrap();
        assert_eq!(
            result.detection,
            ProviderDetection::Detected {
                version: expected.into()
            }
        );
        let executable = result.executable.unwrap();
        assert_eq!(executable.candidate.launch_path, path);
        assert_eq!(executable.search_path, fixture.root.as_os_str());
    }
}

#[test]
fn override_failure_and_wrong_antigravity_identity_never_fall_back() {
    let fixture = DiscoveryFixture::new();
    fixture.executable("codex", "codex-cli 0.99.0", "");
    let result = fixture
        .discovery()
        .detect(
            &ProviderSettings {
                provider: Provider::Codex,
                enabled: true,
                executable: Some(fixture.root.join("missing")),
                proxy: None
            },
            || false
        )
        .unwrap();
    assert!(matches!(
        result.detection,
        ProviderDetection::InvalidOverride(_)
    ));
    assert!(result.executable.is_none());
    fixture.executable("agy", "1.2.3", "Unrelated deployment tool");
    let result = fixture
        .discovery()
        .detect(
            &ProviderSettings {
                provider: Provider::Antigravity,
                enabled: true,
                executable: None,
                proxy: None
            },
            || false
        )
        .unwrap();
    assert_eq!(result.detection, ProviderDetection::WrongExecutable);
    assert_eq!(
        result.executable.unwrap().candidate.launch_path,
        fixture.root.join("agy")
    );
}

#[test]
fn disabled_and_cancelled_scans_execute_nothing_and_failures_do_not_hide_other_providers() {
    let fixture = DiscoveryFixture::new();
    let missing = ProviderSettings {
        provider: Provider::Antigravity,
        enabled: false,
        executable: Some(fixture.root.join("missing")),
        proxy: None
    };
    assert_eq!(
        fixture
            .discovery()
            .detect(&missing, || false)
            .unwrap()
            .detection,
        ProviderDetection::Disabled
    );
    assert_eq!(
        fixture
            .discovery()
            .detect(&missing, || true)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::Interrupted
    );
    let codex = fixture.executable("codex", "codex-cli 0.99.0", "");
    let config = ChatConfig {
        directory: None,
        invalid_proxies: Vec::new(),
        proxy: None,
        providers: vec![
            ProviderSettings {
                enabled: true,
                ..missing
            },
            ProviderSettings {
                provider: Provider::Codex,
                enabled: true,
                executable: Some(codex),
                proxy: None
            },
        ]
    };
    let results = fixture.discovery().scan(&config, || false).unwrap();
    assert!(matches!(
        results[0].detection,
        ProviderDetection::InvalidOverride(_)
    ));
    assert!(matches!(
        results[1].detection,
        ProviderDetection::Detected { .. }
    ));
}

#[test]
fn malformed_versions_and_failed_commands_are_explicit() {
    let fixture = DiscoveryFixture::new();
    for version in [
        "codex-cli unknown",
        "codex-cli 1.x.y",
        "codex-cli 1.2.",
        "codex-cli 1.2.3 4.5.6",
        "codex-cli 1.2.3\nnoise"
    ] {
        let path = fixture.executable("codex", version, "");
        let result = fixture
            .discovery()
            .detect(
                &ProviderSettings {
                    provider: Provider::Codex,
                    enabled: true,
                    executable: Some(path),
                    proxy: None
                },
                || false
            )
            .unwrap();
        assert_eq!(result.detection, ProviderDetection::InvalidVersion);
    }
    let path = fixture.executable("codex", "codex-cli 1.2.3", "");
    std::fs::write(
        &path,
        "#!/bin/sh\nprintf 'sensitive diagnostic' >&2\nexit 9\n"
    )
    .unwrap();
    let result = fixture
        .discovery()
        .detect(
            &ProviderSettings {
                provider: Provider::Codex,
                enabled: true,
                executable: Some(path),
                proxy: None
            },
            || false
        )
        .unwrap();
    let ProviderDetection::Failed(reason) = result.detection else {
        panic!("expected explicit failure")
    };
    assert!(!reason.contains("sensitive diagnostic"));
}

#[test]
#[ignore = "Explicit local CLI smoke probe; runs only --version/--help, without authentication or prompts"]
fn local_cli_smoke() {
    let discovery = ProviderDiscovery::new(ExecutableResolver {
        home: std::env::var_os("HOME").map(PathBuf::from).unwrap(),
        shell: None,
        search_path: std::env::var_os("PATH").unwrap(),
        path_extensions: "".into()
    });
    for provider in Provider::ALL {
        let result = discovery
            .detect(
                &ProviderSettings {
                    provider,
                    enabled: true,
                    executable: None,
                    proxy: None
                },
                || false
            )
            .unwrap();
        println!("{}: {:?}", provider.name(), result.detection);
        assert!(
            matches!(result.detection, ProviderDetection::Detected { .. }),
            "{} not detected: {:?}",
            provider.name(),
            result.detection
        );
    }
}

#[test]
fn help_probe_reads_stderr_when_stdout_is_empty() {
    let fixture = DiscoveryFixture::new();
    let path = fixture.root.join("agy");
    std::fs::write(
        &path,
        "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then\n  printf '1.5.26\\n'\n  exit 0\nfi\nprintf 'Usage of agy:\\n  acp\\n' >&2\n"
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
    }
    let result = fixture
        .discovery()
        .detect(
            &ProviderSettings {
                provider: Provider::Antigravity,
                enabled: true,
                executable: Some(path),
                proxy: None
            },
            || false
        )
        .unwrap();
    assert_eq!(
        result.detection,
        ProviderDetection::Detected {
            version: "1.5.26".into()
        }
    );
}

#[test]
fn provider_owned_locations_follow_path_and_never_replace_explicit_overrides() {
    let fixture = DiscoveryFixture::new();
    for (provider, relative, version, help) in [
        (
            Provider::Claude,
            ".local/bin/claude",
            "2.1.0 (Claude Code)",
            ""
        ),
        (
            Provider::Antigravity,
            ".local/bin/agy",
            "1.5.26",
            "Usage of agy:\n  acp\n"
        )
    ] {
        let local = fixture.root.join(relative);
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        let staged = fixture.executable("staged", version, help);
        std::fs::rename(staged, &local).unwrap();
        let settings = ProviderSettings {
            provider,
            enabled: true,
            executable: None,
            proxy: None
        };
        let result = fixture.discovery().detect(&settings, || false).unwrap();
        assert_eq!(result.executable.unwrap().candidate.launch_path, local);
        assert!(matches!(
            result.detection,
            ProviderDetection::Detected { .. }
        ));
        let wrong = fixture.executable(provider.executable_name(), "other 1.2.3", "Other product");
        let result = fixture.discovery().detect(&settings, || false).unwrap();
        assert_eq!(result.detection, ProviderDetection::WrongExecutable);
        assert_eq!(result.executable.unwrap().candidate.launch_path, wrong);
        let result = fixture
            .discovery()
            .detect(
                &ProviderSettings {
                    executable: Some(fixture.root.join("missing")),
                    ..settings
                },
                || false
            )
            .unwrap();
        assert!(matches!(
            result.detection,
            ProviderDetection::InvalidOverride(_)
        ));
    }
}
