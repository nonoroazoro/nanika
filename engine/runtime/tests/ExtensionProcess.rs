use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nanika_extension_package::ExtensionContributions;
use nanika_host::{ExtensionLimits, ExtensionProcess, ExtensionSearchCoordinator, SupervisorError};
use nanika_search::{SearchOwner, UsageMap};

#[path = "support/TestHostServices.rs"]
mod test_host_services;

use test_host_services::TestHostServices;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_nanika-extension-fixture"))
}

#[test]
fn view_revisions_reject_precision_loss_before_reaching_the_frontend() {
    for initial in [true, false] {
        let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
        let coordinator = ExtensionSearchCoordinator::new();
        let flag = if initial {
            "--unsafe-view-revision"
        } else {
            "--unsafe-update-revision"
        };
        coordinator
            .register_source(
                "fixture.extension",
                _fixture_source([flag.into(), "--view-update-title=literal".into()]),
                owner.handle(),
                fixture_contributions(),
                Default::default()
            )
            .unwrap();
        let instance = coordinator.instance_id("fixture.extension").unwrap();
        let opened = coordinator
            .invoke(
                "fixture.extension",
                instance,
                1,
                "fixture.view",
                nanika_protocol::VIEW_OPEN_ACTION_ID
            )
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        let error = if initial {
            opened.unwrap_err().to_string()
        } else {
            let nanika_host::ExtensionInvocationOutcome::Completed {
                effect:
                    nanika_protocol::NavigationEffect::Push {
                        view_id, revision, ..
                    },
                ..
            } = opened.unwrap()
            else {
                panic!("Expected a pushed view")
            };
            coordinator
                .view_event(
                    "fixture.extension",
                    instance,
                    1,
                    view_id,
                    revision,
                    nanika_protocol::ViewEvent::Resumed
                )
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap_err()
                .to_string()
        };
        assert!(error.contains("JSON-safe integer"), "{error}");
        coordinator.shutdown();
        owner.shutdown();
    }
}

#[test]
fn background_work_is_instance_scoped_and_updates_without_an_open_view() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let coordinator = ExtensionSearchCoordinator::new();
    assert!(!coordinator.has_background_work());
    coordinator
        .register_source(
            "fixture.work",
            _fixture_source(["--background-work".into()]),
            owner.handle(),
            Default::default(),
            Default::default()
        )
        .unwrap();
    wait_for_review_condition(|| coordinator.has_background_work());
    coordinator
        .refresh("fixture.work", 1)
        .unwrap()
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert!(!coordinator.has_background_work());
    coordinator.shutdown();
    assert!(!coordinator.has_background_work());
    owner.shutdown();
}

#[test]
fn refresh_failure_keeps_prepared_locales_and_source_after_the_process_stops() {
    use nanika_localization::{ResourceSet, SupportedLocale};
    for id in ["failed", "missing"] {
        let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
        let coordinator = ExtensionSearchCoordinator::new();
        let mut source = _fixture_source([
            "--fail-refresh".into(),
            format!("--refresh-error-message={id}").into()
        ]);
        source.localization = Some(Arc::new(
            ResourceSet::new(
                SupportedLocale::English,
                [
                    (
                        SupportedLocale::English,
                        vec![(
                            "en.ftl".into(),
                            "failed = Could not refresh the catalog".into()
                        )]
                    ),
                    (
                        SupportedLocale::SimplifiedChinese,
                        vec![("zh.ftl".into(), "failed = 无法刷新目录".into())]
                    )
                ]
                .into(),
                true
            )
            .unwrap()
        ));
        coordinator
            .register_source(
                "fixture.localized-error",
                source,
                owner.handle(),
                Default::default(),
                Default::default()
            )
            .unwrap();
        let completion = coordinator
            .refresh("fixture.localized-error", 1)
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap_err();
        let diagnostic = coordinator.first_error().expect("retained diagnostic");
        coordinator.shutdown();
        owner.shutdown();
        let serialized = serde_json::to_value(&completion).unwrap();
        let failure = std::error::Error::source(&diagnostic)
            .unwrap()
            .downcast_ref::<SupervisorError>()
            .unwrap();
        if id == "failed" {
            let SupervisorError::Reported(error) = failure else {
                panic!("expected admitted business error: {failure}");
            };
            assert_eq!(error.error.code, "refresh_failed");
            assert_eq!(serialized["kind"], "extension");
            assert_eq!(
                serialized["error"]["messages"]["en"],
                "Could not refresh the catalog"
            );
            assert_eq!(serialized["error"]["messages"]["zh-Hans"], "无法刷新目录");
            assert_eq!(
                error.error.detail.as_deref(),
                Some("fixture scan could not read its source")
            );
            assert_eq!(
                error.messages[&SupportedLocale::English],
                "Could not refresh the catalog"
            );
            assert_eq!(
                error.messages[&SupportedLocale::SimplifiedChinese],
                "无法刷新目录"
            );
        } else {
            assert_eq!(serialized["code"], "extensionProtocol");
            assert!(matches!(failure, SupervisorError::UnexpectedMessage(_)));
            assert!(failure.to_string().contains("missing: unknown message"));
        }
    }
}

#[test]
fn pushed_and_updated_view_messages_use_the_instance_resource_owner() {
    for (initial, update) in [
        ("label", "label"),
        ("missing", "label"),
        ("label", "missing")
    ] {
        let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
        let coordinator = ExtensionSearchCoordinator::new();
        let mut source = _fixture_source([
            format!("--view-title={initial}").into(),
            format!("--view-update-title={update}").into()
        ]);
        source.localization = Some(Arc::new(
            nanika_localization::ResourceSet::new(
                nanika_localization::SupportedLocale::English,
                [(
                    nanika_localization::SupportedLocale::English,
                    vec![("en.ftl".into(), "label = View".into())]
                )]
                .into(),
                false
            )
            .unwrap()
        ));
        coordinator
            .register_source(
                "fixture.extension",
                source,
                owner.handle(),
                fixture_contributions(),
                Default::default()
            )
            .unwrap();
        let instance = coordinator.instance_id("fixture.extension").unwrap();
        let opened = coordinator
            .invoke(
                "fixture.extension",
                instance,
                1,
                "fixture.view",
                nanika_protocol::VIEW_OPEN_ACTION_ID
            )
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        if initial == "missing" {
            assert!(opened.unwrap_err().to_string().contains("missing"));
        } else {
            let nanika_host::ExtensionInvocationOutcome::Completed {
                effect:
                    nanika_protocol::NavigationEffect::Push {
                        view_id,
                        revision,
                        view
                    },
                ..
            } = opened.unwrap()
            else {
                panic!("Expected a pushed view")
            };
            let nanika_protocol::View::Detail { detail } = view.as_ref() else {
                panic!("Expected detail")
            };
            assert_eq!(detail.title, Some(nanika_protocol::message("label", [])));
            let updated = coordinator
                .view_event(
                    "fixture.extension",
                    instance,
                    1,
                    view_id,
                    revision,
                    nanika_protocol::ViewEvent::Resumed
                )
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            if update == "missing" {
                assert!(updated.unwrap_err().to_string().contains("missing"));
            } else {
                assert!(updated.unwrap().view.is_some());
            }
            assert_eq!(detail.title, Some(nanika_protocol::message("label", [])));
        }
        coordinator.shutdown();
        owner.shutdown();
    }
}

#[test]
fn fixture_completes_handshake_and_shutdown() {
    let fixture = fixture_path();
    assert!(
        fixture.is_file(),
        "fixture is not built: {}",
        fixture.display()
    );

    let mut extension = ExtensionProcess::spawn(fixture).expect("fixture should spawn");
    extension
        .initialize("initialize-1")
        .expect("fixture should initialize");
    extension.shutdown().expect("fixture should shut down");
}

#[test]
fn initialized_process_cannot_silently_ignore_a_new_initial_configuration() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).unwrap();
    extension.initialize("initial").unwrap();
    let configuration = nanika_protocol::ExtensionConfiguration::new(
        [("value".into(), serde_json::json!(42))].into()
    );
    let error = extension
        .initialize_with_configuration("reinitialize", configuration.clone())
        .unwrap_err();
    assert!(error.to_string().contains("already initialized"));
    extension
        .apply_configuration("explicit-update", configuration)
        .unwrap();
    extension.shutdown().unwrap();
}

#[test]
fn factory_registration_delivers_configuration_in_exactly_one_handshake() {
    let root = std::env::temp_dir().join(format!("nanika-factory-config-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let coordinator = ExtensionSearchCoordinator::new();
    let configuration = nanika_protocol::ExtensionConfiguration::new(
        [("value".into(), serde_json::json!(42))].into()
    );
    coordinator
        .register_source(
            "fixture.configuration",
            _fixture_source([format!("--data-root={}", root.display()).into()]),
            owner.handle(),
            Default::default(),
            configuration.clone()
        )
        .unwrap();
    coordinator
        .refresh("fixture.configuration", 1)
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    coordinator.shutdown();
    assert_eq!(
        std::fs::read_to_string(root.join("initialize-fixture.configuration.starts")).unwrap(),
        format!("{configuration:?}\n")
    );
    owner.shutdown();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn fixture_acknowledges_configuration_through_the_supervised_protocol() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).expect("fixture should spawn");
    extension
        .initialize("initialize-configuration")
        .expect("fixture should initialize");

    extension
        .apply_configuration("apply-configuration", Default::default())
        .expect("fixture configuration should apply");
    extension.shutdown().expect("fixture should shut down");
}

#[test]
fn uncorrelated_extension_error_fails_the_waiting_operation() {
    let mut extension = ExtensionProcess::spawn_with(
        fixture_path(),
        ["--error-after-initialize".into()],
        ExtensionLimits::default()
    )
    .expect("fixture should spawn");
    extension
        .initialize("initialize-background-error")
        .expect("fixture should initialize");

    let error = extension
        .apply_configuration("apply-after-background-error", Default::default())
        .expect_err("uncorrelated errors must not leave configuration pending");

    assert!(error.to_string().contains("without a request id"));
}

#[test]
fn protocol_operations_require_initialization() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).expect("fixture should spawn");
    let error = extension
        .query("query-before-initialize", 1, "fixture")
        .expect_err("query should require initialization");
    assert!(matches!(error, SupervisorError::UnexpectedMessage(_)));
}

#[test]
fn fixture_contributes_a_generation_tagged_search_snapshot() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).expect("fixture should spawn");
    extension
        .initialize("initialize-query")
        .expect("fixture should initialize");
    let entries = extension
        .query("query-1", 7, "calculator")
        .expect("fixture should return candidates");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "calculator".into());
    assert_eq!(entries[0].aliases, ["fixture alias".into()]);
    extension.shutdown().expect("fixture should shut down");
}

#[test]
fn fixture_completes_a_generation_tagged_invocation() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).expect("fixture should spawn");
    extension
        .initialize("initialize-invoke")
        .expect("fixture should initialize");
    extension
        .invoke("invoke-1", 7, "fixture.entry", "fixture.run")
        .expect("fixture action should complete");
    extension.shutdown().expect("fixture should shut down");
}

#[test]
fn extension_invocation_uses_the_common_host_service_boundary() {
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let extension = _fixture_source(["--request-launch-on-invoke".into()]);
    let services = Arc::new(TestHostServices::new());
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator.set_host_services(services.clone());
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");
    coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            1,
            "fixture.entry",
            "fixture.run"
        )
        .expect("action should enqueue");

    let deadline = Instant::now() + Duration::from_secs(1);
    while services.request_count() == 0 {
        assert!(Instant::now() < deadline, "host service should be called");
        std::thread::yield_now();
    }
    drop(coordinator);
    owner.shutdown();
}

#[test]
fn fixture_completes_a_generation_tagged_refresh() {
    let mut extension = ExtensionProcess::spawn(fixture_path()).expect("fixture should spawn");
    extension
        .initialize("initialize-refresh")
        .expect("fixture should initialize");
    extension
        .refresh("refresh-1", 9)
        .expect("fixture refresh should complete");
    extension.shutdown().expect("fixture should shut down");
}

#[test]
fn coordinator_dispatches_refresh_off_the_caller_thread() {
    let marker =
        std::env::temp_dir().join(format!("nanika-extension-refresh-{}", std::process::id()));
    let _ = std::fs::remove_file(&marker);
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let extension = _fixture_source([format!("--mark-refresh={}", marker.display()).into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");

    let completion = coordinator
        .refresh("fixture.extension", 9)
        .expect("refresh should enqueue");

    completion
        .recv_timeout(Duration::from_secs(2))
        .expect("refresh should acknowledge completion")
        .expect("refresh should succeed");

    let deadline = Instant::now() + Duration::from_secs(1);
    while !marker.exists() {
        assert!(Instant::now() < deadline, "refresh should reach extension");
        std::thread::yield_now();
    }
    drop(coordinator);
    owner.shutdown();
    let _ = std::fs::remove_file(marker);
}

#[test]
fn extension_snapshot_reaches_the_shared_search_owner() {
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let search = owner.handle();
    let generation = search
        .begin_query("calculator")
        .expect("query should enqueue");
    let coordinator = ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "fixture.extension",
            _fixture_source([]),
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");
    coordinator.query(generation, "calculator");

    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if let Some(snapshot) = search.latest_snapshot()
            && snapshot.generation == generation
            && snapshot.results.len() == 1
        {
            assert_eq!(
                snapshot.results[0].candidate.extension_id(),
                "fixture.extension"
            );
            break;
        }
        assert!(Instant::now() < deadline, "search snapshot should arrive");
        std::thread::yield_now();
    }
    drop(coordinator);
    owner.shutdown();
}

#[test]
fn queued_refreshes_wait_for_their_own_completion() {
    let root = cancellation_marker("refresh-completion");
    std::fs::create_dir_all(&root).unwrap();
    let blocker = root.join("refresh-fixture.extension-1.block");
    std::fs::write(&blocker, b"wait").unwrap();
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let extension = _fixture_source([format!("--data-root={}", root.display()).into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let first = coordinator.refresh("fixture.extension", 9).unwrap();
    let second = coordinator.refresh("fixture.extension", 9).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let entered = root.join("refresh-fixture.extension-1.entered");
    while !entered.exists() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    // Always release the fixture before assertions so regressions cannot strand it.
    let was_entered = entered.exists();
    let first_pending = matches!(first.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    let second_pending = matches!(second.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    std::fs::remove_file(blocker).unwrap();
    let first_result = first.recv_timeout(Duration::from_secs(3));
    let second_result = second.recv_timeout(Duration::from_secs(3));
    drop(coordinator);
    owner.shutdown();
    std::fs::remove_dir_all(root).unwrap();
    assert!(was_entered && first_pending && second_pending);
    first_result.unwrap().unwrap();
    second_result.unwrap().unwrap();
}

#[test]
fn root_refresh_isolates_failures_and_skips_static_contributors() {
    let root = cancellation_marker("refresh-isolation");
    std::fs::create_dir_all(&root).unwrap();
    let refreshed = root.join("healthy");
    let skipped = root.join("static");
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .refresh_root_search(1)
        .expect("zero-extension host refresh succeeds");
    for (id, argument, contributions) in [
        (
            "test.failed",
            "--fail-refresh".to_owned(),
            fixture_contributions()
        ),
        (
            "test.healthy",
            format!("--mark-refresh={}", refreshed.display()),
            fixture_contributions()
        ),
        (
            "test.static",
            format!("--mark-refresh={}", skipped.display()),
            nanika_extension_package::ExtensionContributions::default()
        )
    ] {
        let extension = _fixture_source([argument.into()]);
        coordinator
            .register_source(
                id,
                extension,
                owner.handle(),
                contributions,
                Default::default()
            )
            .unwrap();
    }
    let result = coordinator.refresh_root_search(1);
    drop(coordinator);
    owner.shutdown();
    let healthy_completed = refreshed.exists();
    let static_skipped = !skipped.exists();
    std::fs::remove_dir_all(root).unwrap();
    let error = result.expect_err("refresh failure must propagate");
    assert_eq!(error.len(), 1);
    assert_eq!(error[0].extension_id.as_deref(), Some("test.failed"));
    assert!(
        matches!(&error[0].error, nanika_host::OperationError::Extension { error }
        if error.error.code == "refresh_failed")
    );
    assert!(healthy_completed && static_skipped);
}

#[test]
fn extension_search_worker_dispatches_off_the_caller_thread() {
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let search = owner.handle();
    let extension = _fixture_source([]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");
    let generation = search
        .begin_query("calculator")
        .expect("query should enqueue");
    coordinator.query(generation, "calculator");

    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if let Some(snapshot) = search.latest_snapshot()
            && snapshot.generation == generation
            && snapshot.results.len() == 1
        {
            assert_eq!(snapshot.results[0].candidate.title(), &"calculator".into());
            break;
        }
        assert!(Instant::now() < deadline, "worker snapshot should arrive");
        std::thread::yield_now();
    }
    drop(coordinator);
    owner.shutdown();
}

#[test]
fn extension_worker_publishes_incremental_snapshots() {
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let search = owner.handle();
    let (published, received) = std::sync::mpsc::channel();
    let observed = search.clone();
    search.set_notifier(Arc::new(move || {
        if let Some(snapshot) = observed.latest_snapshot() {
            let _ = published.send(snapshot);
        }
    }));
    let extension = _fixture_source(["--incremental-query".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");
    let generation = search.begin_query("").expect("query should enqueue");
    coordinator.query(generation, "");

    let mut saw_partial = false;
    loop {
        let snapshot = received
            .recv_timeout(Duration::from_secs(2))
            .expect("query publication");
        if snapshot.generation != generation {
            continue;
        }
        if snapshot
            .results
            .iter()
            .any(|row| row.candidate.title() == &"Partial".into())
        {
            assert_eq!(snapshot.pending_extensions, ["fixture.extension"]);
            saw_partial = true;
        }
        if snapshot
            .results
            .iter()
            .any(|row| row.candidate.title() == &"Fixture".into())
        {
            assert!(saw_partial, "partial data must publish before completion");
            assert!(snapshot.pending_extensions.is_empty());
            break;
        }
    }
    search.set_notifier(Arc::new(|| {}));
    drop(coordinator);
    owner.shutdown();
}

#[test]
fn coordinator_shutdown_cancels_a_running_action() {
    let marker = std::env::temp_dir().join(format!(
        "nanika-extension-action-hang-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&marker);
    let owner = SearchOwner::spawn(UsageMap::new()).expect("search owner should start");
    let search = owner.handle();
    let extension = _fixture_source([format!("--hang-invoke={}", marker.display()).into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search,
            fixture_contributions(),
            Default::default()
        )
        .expect("worker should register");
    coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            1,
            "fixture.entry",
            "fixture.run"
        )
        .expect("action should enqueue");
    let deadline = Instant::now() + Duration::from_secs(1);
    while !marker.exists() {
        assert!(Instant::now() < deadline, "fixture action should start");
        std::thread::yield_now();
    }

    let started_at = Instant::now();
    drop(coordinator);
    assert!(started_at.elapsed() < Duration::from_secs(1));
    owner.shutdown();
    let _ = std::fs::remove_file(marker);
}

#[test]
fn stderr_is_drained_into_a_bounded_tail() {
    let limits = ExtensionLimits {
        stderr_tail_bytes: 128,
        ..ExtensionLimits::default()
    };
    let mut extension =
        ExtensionProcess::spawn_with(fixture_path(), ["--write-stderr".into()], limits)
            .expect("fixture should spawn");
    extension
        .initialize("initialize-stderr")
        .expect("fixture should initialize");
    let deadline = Instant::now() + Duration::from_secs(1);
    while extension.stderr_tail().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    let stderr = extension.stderr_tail();
    assert!(!stderr.is_empty());
    assert!(stderr.len() <= 128);
    extension.shutdown().expect("fixture should shut down");
}

fn fixture_contributions() -> ExtensionContributions {
    ExtensionContributions {
        root_search: Some(nanika_extension_package::RootSearchContribution::default()),
        ..ExtensionContributions::default()
    }
}

#[path = "support/PendingHostService.rs"]
mod pending_host_service;

fn wait_for_review_condition(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "extension condition did not arrive"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn cancellation_marker(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "nanika-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

#[test]
fn superseded_query_error_is_drained_before_the_current_query() {
    let marker = cancellation_marker("query-cancellation");
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source([format!("--cancel-query={}", marker.display()).into()]);
    let coordinator = ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let first = search.begin_query("blocked").unwrap();
    coordinator.query(first, "blocked");
    wait_for_review_condition(|| marker.exists());
    let latest = search
        .begin_query_with_expected_extensions("latest", ["fixture.extension".to_owned()])
        .unwrap();
    coordinator.query(latest, "latest");
    wait_for_review_condition(|| {
        search.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == latest && snapshot.pending_extensions.is_empty()
        })
    });
    let snapshot = search.latest_snapshot().unwrap();
    coordinator.shutdown();
    std::fs::remove_file(marker).unwrap();
    assert_eq!(snapshot.results.len(), 1);
    assert_eq!(snapshot.results[0].candidate.title(), &"latest".into());
}

#[test]
fn cancellation_uses_the_actual_terminal_result_and_unique_invocation_ids() {
    let marker = cancellation_marker("invocation-correlation");
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let extension = _fixture_source([
        format!("--cancel-invoke={}", marker.display()).into(),
        "--complete-on-cancel".into()
    ]);
    let coordinator = ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let first = coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            7,
            "fixture.entry",
            "fixture.run"
        )
        .unwrap();
    wait_for_review_condition(|| marker.exists());
    let first_request = std::fs::read_to_string(&marker).unwrap();
    coordinator
        .cancel_invocation("fixture.extension", 1)
        .unwrap();
    let first_result = first.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let second = coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            7,
            "fixture.entry",
            "fixture.run"
        )
        .unwrap();
    wait_for_review_condition(|| {
        std::fs::read_to_string(&marker).is_ok_and(|request| request != first_request)
    });
    let premature_result = second.recv_timeout(Duration::from_millis(100));
    coordinator
        .cancel_invocation("fixture.extension", 2)
        .unwrap();
    let second_result = second.recv_timeout(Duration::from_secs(5));
    coordinator.shutdown();
    std::fs::remove_file(marker).unwrap();
    assert!(
        matches!(
            first_result,
            nanika_host::ExtensionInvocationOutcome::Completed { .. }
        ),
        "a completion that wins cancellation remains completed"
    );
    assert!(
        matches!(
            premature_result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ),
        "duplicate old result must not complete the second action"
    );
    assert!(matches!(
        second_result,
        Ok(Ok(
            nanika_host::ExtensionInvocationOutcome::Completed { .. }
        ))
    ));
}

#[test]
fn accepted_host_service_result_survives_action_cancellation() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let services = Arc::new(pending_host_service::PendingHostService::default());
    let extension = _fixture_source(["--request-launch-on-invoke".into()]);
    let coordinator = ExtensionSearchCoordinator::new();
    coordinator.set_host_services(services.clone());
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let invocation = coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            1,
            "fixture.entry",
            "fixture.run"
        )
        .unwrap();
    wait_for_review_condition(|| services.submitted());
    coordinator
        .cancel_invocation("fixture.extension", 1)
        .unwrap();
    let premature_result = invocation.recv_timeout(Duration::from_millis(100));
    let delivered = services.complete(Ok(nanika_protocol::HostServiceResponse::Launched));
    let result = invocation.recv_timeout(Duration::from_secs(5));
    coordinator.shutdown();
    assert!(matches!(
        premature_result,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(
        delivered,
        "host service response receiver must remain alive"
    );
    assert!(matches!(
        result,
        Ok(Ok(
            nanika_host::ExtensionInvocationOutcome::Completed { .. }
        ))
    ));
}

#[test]
fn host_service_failures_retain_admission_facts_and_localized_causes() {
    use nanika_localization::{ResourceSet, SupportedLocale};
    const DETAIL: &str = "EACCES: /Original/私密.txt";
    for stage in ["prepare", "admit", "failed", "unconfirmed", "cancel"] {
        let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
        let coordinator = Arc::new(ExtensionSearchCoordinator::new());
        let weak = Arc::downgrade(&coordinator);
        let services = Arc::new(match stage {
            "prepare" => pending_host_service::PendingHostService::reject_preparation(DETAIL),
            "admit" => pending_host_service::PendingHostService::reject_admission(DETAIL),
            "cancel" => pending_host_service::PendingHostService::stop_during_prepare(move || {
                weak.upgrade()
                    .unwrap()
                    .cancel_invocation("fixture.extension", 1)
                    .unwrap();
            }),
            _ => Default::default()
        });
        coordinator.set_host_services(services.clone());
        let mut source = _fixture_source(["--request-launch-on-invoke".into()]);
        source.localization = Some(Arc::new(
            ResourceSet::new(
                SupportedLocale::English,
                [
                    (
                        SupportedLocale::English,
                        vec![(
                            "en.ftl".into(),
                            include_str!("../../../apps/extensions/built-in/system/locales/en.ftl")
                                .into()
                        )]
                    ),
                    (
                        SupportedLocale::SimplifiedChinese,
                        vec![(
                            "zh-Hans.ftl".into(),
                            include_str!(
                                "../../../apps/extensions/built-in/system/locales/zh-Hans.ftl"
                            )
                            .into()
                        )]
                    )
                ]
                .into(),
                true
            )
            .unwrap()
        ));
        coordinator
            .register_source(
                "fixture.extension",
                source,
                owner.handle(),
                fixture_contributions(),
                Default::default()
            )
            .unwrap();
        let invocation = coordinator
            .invoke(
                "fixture.extension",
                coordinator.instance_id("fixture.extension").unwrap(),
                7,
                "fixture.entry",
                "fixture.run"
            )
            .unwrap();
        if matches!(stage, "failed" | "unconfirmed") {
            wait_for_review_condition(|| services.submitted());
            coordinator
                .cancel_invocation("fixture.extension", 1)
                .unwrap();
            assert!(matches!(
                invocation.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ));
            if stage == "failed" {
                assert!(services.complete(Err(DETAIL.into())));
            } else {
                services.disconnect();
            }
        }
        let result = invocation.recv_timeout(Duration::from_secs(5));
        coordinator.shutdown();
        owner.shutdown();
        assert_eq!(
            services.admissions(),
            usize::from(matches!(stage, "failed" | "unconfirmed"))
        );
        if stage == "cancel" {
            assert_eq!(
                result.unwrap().unwrap(),
                nanika_host::ExtensionInvocationOutcome::Cancelled
            );
            continue;
        }
        let error = result.unwrap().unwrap_err();
        assert!(!format!("{error:?}").contains("私密"));
        let nanika_host::OperationError::Extension { error } = error else {
            panic!("localized service failure");
        };
        let (code, english, chinese, detail) = match stage {
            "prepare" | "admit" => ("host_service_rejected", "did not accept", "未受理", DETAIL),
            "failed" => (
                "host_service_failed",
                "reported a failure",
                "报告了失败",
                DETAIL
            ),
            _ => (
                "host_service_unconfirmed",
                "could not confirm",
                "无法确认",
                "host service closed before replying"
            )
        };
        assert_eq!(error.error.code, code);
        assert_eq!(error.error.detail.as_deref(), Some(detail));
        assert!(error.messages[&SupportedLocale::English].contains(english));
        assert!(error.messages[&SupportedLocale::SimplifiedChinese].contains(chinese));
    }
}

#[test]
fn invocation_admission_waits_for_capacity_and_queued_cancellation_does_not_execute() {
    let marker = cancellation_marker("admission");
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let extension = _fixture_source([format!("--cancel-invoke={}", marker.display()).into()]);
    let coordinator = ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            owner.handle(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let first = coordinator
        .invoke(
            "fixture.extension",
            coordinator.instance_id("fixture.extension").unwrap(),
            1,
            "fixture.entry",
            "fixture.run"
        )
        .unwrap();
    wait_for_review_condition(|| marker.exists());
    let first_request = std::fs::read_to_string(&marker).unwrap();
    let mut queued = Vec::new();
    for _ in 0..16 {
        queued.push(
            coordinator
                .invoke(
                    "fixture.extension",
                    coordinator.instance_id("fixture.extension").unwrap(),
                    1,
                    "fixture.entry",
                    "fixture.run"
                )
                .unwrap()
        );
    }
    for id in 2..=17 {
        coordinator
            .cancel_invocation("fixture.extension", id)
            .unwrap();
    }
    let coordinator = Arc::new(coordinator);
    let submitting = Arc::clone(&coordinator);
    let (admitted, admission) = std::sync::mpsc::sync_channel(1);
    let thread = std::thread::spawn(move || {
        admitted
            .send(submitting.invoke(
                "fixture.extension",
                submitting.instance_id("fixture.extension").unwrap(),
                1,
                "fixture.entry",
                "fixture.run"
            ))
            .unwrap();
    });
    let premature_admission = admission.recv_timeout(Duration::from_millis(100));
    coordinator
        .cancel_invocation("fixture.extension", 1)
        .unwrap();
    let first_result = first.recv_timeout(Duration::from_secs(5)).unwrap();
    let last = admission
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    thread.join().unwrap();
    let queued_results = queued
        .into_iter()
        .map(|response| response.recv_timeout(Duration::from_secs(5)))
        .collect::<Vec<_>>();
    wait_for_review_condition(|| {
        std::fs::read_to_string(&marker).is_ok_and(|request| request != first_request)
    });
    let last_request = std::fs::read_to_string(&marker).unwrap();
    let coordinator = Arc::try_unwrap(coordinator).ok().unwrap();
    coordinator.shutdown();
    let last_result = last.recv_timeout(Duration::from_secs(5));
    std::fs::remove_file(marker).unwrap();
    assert!(matches!(
        premature_admission,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(matches!(
        first_result,
        Ok(nanika_host::ExtensionInvocationOutcome::Cancelled)
    ));
    assert!(queued_results.iter().all(|result| matches!(
        result,
        Ok(Ok(nanika_host::ExtensionInvocationOutcome::Cancelled))
    )));
    assert!(
        last_request.ends_with("-18"),
        "cancelled queued work must never reach the extension"
    );
    assert!(matches!(last_result, Ok(Err(_))));
}

#[test]
fn query_completes_while_refresh_is_waiting_for_its_terminal_acknowledgement() {
    let marker = cancellation_marker("query-during-refresh");
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source([
        "--defer-refresh-until-query".into(),
        format!("--mark-refresh={}", marker.display()).into()
    ]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let completion = coordinator.refresh("fixture.extension", 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !marker.exists() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    let started = marker.exists();
    let pending = completion.try_recv().is_err();
    let generation = search.begin_query("during scan").unwrap();
    coordinator.query(generation, "during scan");
    let refreshed = completion.recv_timeout(Duration::from_secs(3));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut queried = false;
    while Instant::now() < deadline {
        if search.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation && snapshot.results.len() == 1
        }) {
            queried = true;
            break;
        }
        std::thread::yield_now();
    }
    coordinator.shutdown();
    owner.shutdown();
    if marker.exists() {
        std::fs::remove_file(marker).unwrap();
    }
    assert!(started && pending && queried);
    refreshed.unwrap().unwrap();
}

#[test]
fn refresh_requeries_the_same_generation_with_an_entry_patch() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source(["--patch-query".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let generation = search.begin_query("").unwrap();
    coordinator.query(generation, "");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !search
        .latest_snapshot()
        .is_some_and(|snapshot| snapshot.results.len() == 3)
    {
        assert!(Instant::now() < deadline, "baseline snapshot should arrive");
        std::thread::yield_now();
    }
    coordinator
        .refresh("fixture.extension", generation)
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut updated = false;
    while Instant::now() < deadline {
        if let Some(snapshot) = search.latest_snapshot()
            && snapshot.results.len() == 2
            && snapshot
                .results
                .iter()
                .any(|entry| entry.candidate.title() == &"Updated".into())
            && snapshot
                .results
                .iter()
                .any(|entry| entry.candidate.title() == &"Keep".into())
        {
            updated = true;
            break;
        }
        std::thread::yield_now();
    }
    coordinator.shutdown();
    owner.shutdown();
    assert!(
        updated,
        "patch must keep unrelated entries and remove only named identities"
    );
}

#[test]
fn cancelled_patch_requires_a_new_baseline_in_the_same_generation() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source(["--cancel-patch-once".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let generation = search.begin_query("").unwrap();
    coordinator.query(generation, "");
    wait_for_review_condition(|| {
        search.latest_snapshot().is_some_and(|s| {
            s.results
                .iter()
                .any(|e| e.candidate.title() == &"Original".into())
        })
    });
    coordinator.query(generation, "");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut recovered = false;
    while Instant::now() < deadline {
        if search.latest_snapshot().is_some_and(|s| {
            s.generation == generation
                && s.results
                    .iter()
                    .any(|e| e.candidate.title() == &"Updated".into())
        }) {
            recovered = true;
            break;
        }
        std::thread::yield_now();
    }
    coordinator.shutdown();
    owner.shutdown();
    assert!(
        recovered,
        "discarded patches must be recovered before resuming incremental replies"
    );
}

#[test]
fn cumulative_catalog_patches_exceeding_eight_mib_remain_searchable() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let (sent, received) = std::sync::mpsc::channel();
    search.set_notifier(Arc::new(move || {
        let _ = sent.send(());
    }));
    let extension = _fixture_source(["--large-catalog".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            fixture_contributions(),
            Default::default()
        )
        .unwrap();
    let generation = search.begin_query("").unwrap();
    coordinator.query(generation, "");
    for expected in [4000, 6001] {
        loop {
            received
                .recv_timeout(Duration::from_secs(10))
                .expect("complete catalog should arrive");
            if search
                .latest_snapshot()
                .is_some_and(|snapshot| snapshot.results.len() == expected)
            {
                break;
            }
        }
        if expected == 4000 {
            coordinator.query(generation, "");
        }
    }
    let snapshot = search.latest_snapshot().unwrap();
    assert_eq!(
        snapshot.results.first().unwrap().candidate.entry_id(),
        "entry-0"
    );
    assert_eq!(
        snapshot.results.last().unwrap().candidate.entry_id(),
        "entry-999"
    );
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn manifest_contributions_do_not_replace_an_incremental_catalog() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source(["--patch-query".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    let mut contributions = fixture_contributions();
    contributions
        .commands
        .push(nanika_extension_package::CommandContribution {
            command: "fixture.command".into(),
            action: nanika_protocol::Action::primary(
                nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "Run"
            ),
            title: "Manifest command".into(),
            description: "Static command".into(),
            category: None,
            keywords: Vec::new(),
            icon: None
        });
    contributions
        .views
        .push(nanika_extension_package::ViewContribution {
            id: "fixture.view".into(),
            title: "Manifest view".into(),
            description: "Static view".into(),
            category: None,
            keywords: Vec::new(),
            icon: None
        });
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            contributions,
            Default::default()
        )
        .unwrap();
    let generation = search.begin_query("").unwrap();
    coordinator.query(generation, "");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !search
        .latest_snapshot()
        .is_some_and(|snapshot| snapshot.results.len() == 5)
    {
        assert!(Instant::now() < deadline, "baseline snapshot should arrive");
        std::thread::yield_now();
    }
    coordinator
        .refresh("fixture.extension", generation)
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut updated = false;
    while Instant::now() < deadline {
        if let Some(snapshot) = search.latest_snapshot()
            && snapshot.results.len() == 4
            && snapshot
                .results
                .iter()
                .any(|entry| entry.candidate.title() == &"Updated".into())
            && snapshot
                .results
                .iter()
                .any(|entry| entry.candidate.title() == &"Keep".into())
        {
            updated = true;
            break;
        }
        std::thread::yield_now();
    }
    coordinator.shutdown();
    owner.shutdown();
    assert!(
        updated,
        "patch must keep unrelated entries and remove only named identities"
    );
}

#[test]
fn manifest_identity_is_authoritative_when_a_patch_changes_its_action_id() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source(["--patch-query".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    let mut contributions = fixture_contributions();
    contributions
        .commands
        .push(nanika_extension_package::CommandContribution {
            command: "fixture.entry".into(),
            action: nanika_protocol::Action::primary(
                nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "Run"
            ),
            title: "Manifest command".into(),
            description: "Static command".into(),
            category: None,
            keywords: Vec::new(),
            icon: None
        });
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            contributions,
            Default::default()
        )
        .unwrap();
    let generation = search.begin_query("").unwrap();
    coordinator.query(generation, "");
    wait_for_review_condition(|| {
        search.latest_snapshot().is_some_and(|snapshot| {
            snapshot
                .results
                .iter()
                .any(|row| row.candidate.title() == &"Keep".into())
        })
    });
    let baseline = search.latest_snapshot().unwrap();
    coordinator
        .refresh("fixture.extension", generation)
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    wait_for_review_condition(|| {
        search.latest_snapshot().is_some_and(|snapshot| {
            !snapshot
                .results
                .iter()
                .any(|row| row.candidate.entry_id() == "fixture.remove")
        })
    });
    let updated = search.latest_snapshot().unwrap();
    coordinator.shutdown();
    owner.shutdown();
    assert_eq!(
        baseline.results.len(),
        3,
        "manifest identity must replace the conflicting dynamic identity"
    );
    assert_eq!(updated.results.len(), 2);
    let command = updated
        .results
        .iter()
        .find(|row| row.candidate.entry_id() == "fixture.entry")
        .unwrap();
    assert_eq!(command.candidate.title(), &"Manifest command".into());
    assert_eq!(
        command.candidate.action_id(),
        nanika_protocol::COMMAND_EXECUTE_ACTION_ID
    );
}

#[test]
fn catalog_extensions_publish_once_and_search_without_query_messages() {
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let search = owner.handle();
    let extension = _fixture_source(["--catalog-only".into()]);
    let coordinator = ExtensionSearchCoordinator::default();
    coordinator
        .register_source(
            "fixture.extension",
            extension,
            search.clone(),
            ExtensionContributions {
                root_search: Some(nanika_extension_package::RootSearchContribution {
                    mode: nanika_extension_package::RootSearchMode::Catalog
                }),
                ..Default::default()
            },
            Default::default()
        )
        .unwrap();
    for query in ["", "catalog", "entry", ""] {
        let generation = search
            .begin_query_with_expected_extensions(query, ["fixture.extension".into()])
            .unwrap();
        coordinator.query(generation, query);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !search.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation && snapshot.results.len() == 1
        }) {
            assert!(
                Instant::now() < deadline,
                "catalog must remain searchable without extension queries"
            );
            std::thread::yield_now();
        }
    }
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn shutdown_interrupts_a_blocked_input_write_and_joins_the_child() {
    let root = std::env::temp_dir().join(format!("nanika-blocked-input-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let release = root.join("release");
    if release.exists() {
        std::fs::remove_file(&release).unwrap();
    }
    let process = _fixture_source([format!("--block-input={}", root.display()).into()]);
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let coordinator = Arc::new(ExtensionSearchCoordinator::new());
    let configuration = nanika_protocol::ExtensionConfiguration::new(
        [(
            "large".into(),
            serde_json::Value::String("x".repeat(2 * 1024 * 1024))
        )]
        .into()
    );
    coordinator
        .register_source(
            "blocked.extension",
            process,
            owner.handle(),
            Default::default(),
            configuration
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !root.join("ready").exists() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    // The fixture never reads, so a frame larger than the pipe capacity cannot complete.
    std::thread::sleep(Duration::from_millis(100));
    let (sent, received) = std::sync::mpsc::channel();
    let stop = Arc::clone(&coordinator);
    let thread = std::thread::spawn(move || {
        stop.shutdown();
        let _ = sent.send(());
    });
    let stopped = received.recv_timeout(Duration::from_secs(2)).is_ok();
    // Release before asserting so a regression cannot leave the test child or join hanging.
    std::fs::write(&release, b"release").unwrap();
    thread.join().unwrap();
    owner.shutdown();
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        stopped,
        "shutdown must complete without the extension reading or exiting voluntarily"
    );
}

#[test]
fn manifest_baseline_survives_dynamic_progress_without_reranking() {
    for collision in [false, true] {
        let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
        let search = owner.handle();
        let (published, received) = std::sync::mpsc::channel();
        let observed = search.clone();
        search.set_notifier(Arc::new(move || {
            if let Some(snapshot) = observed.latest_snapshot() {
                let _ = published.send(snapshot);
            }
        }));
        let mut args = vec!["--manifest-progress-query".into()];
        if collision {
            args.push("--manifest-collision".into());
        }
        let extension = _fixture_source(args);
        let coordinator = ExtensionSearchCoordinator::new();
        let mut contributions = fixture_contributions();
        contributions
            .commands
            .push(nanika_extension_package::CommandContribution {
                command: "fixture.command".into(),
                title: "Manifest command".into(),
                description: "Manifest-owned identity".into(),
                category: None,
                keywords: Vec::new(),
                icon: None,
                action: nanika_protocol::Action::primary(
                    nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    "Run"
                )
            });
        coordinator
            .register_source(
                "fixture.extension",
                extension,
                search.clone(),
                contributions,
                Default::default()
            )
            .unwrap();
        let generation = search
            .begin_query_with_expected_extensions("", ["fixture.extension".into()])
            .unwrap();
        coordinator.query(generation, "");
        let baseline = loop {
            let snapshot = received.recv_timeout(Duration::from_secs(5)).unwrap();
            if snapshot.generation == generation && snapshot.pending_extensions.is_empty() {
                break snapshot;
            }
        };
        assert_eq!(baseline.results.len(), 2);
        assert!(
            baseline
                .results
                .iter()
                .any(|result| result.candidate.title() == &"Manifest command".into())
        );
        coordinator.query(generation, "");
        let mut saw_pending = false;
        loop {
            let snapshot = received.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(snapshot.results, baseline.results);
            assert!(
                Arc::ptr_eq(&snapshot.results, &baseline.results),
                "progress and manifest collisions must not replace ranked results"
            );
            if snapshot.pending_extensions.is_empty() {
                assert!(saw_pending);
                break;
            }
            saw_pending = true;
        }
        coordinator.shutdown();
        owner.shutdown();
    }
}

#[test]
fn root_and_view_termination_preserve_the_same_host_admission_boundary() {
    for view in [false, true] {
        for during_preparation in [false, true] {
            let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
            let coordinator = Arc::new(ExtensionSearchCoordinator::new());
            let weak = Arc::downgrade(&coordinator);
            let service = Arc::new(if during_preparation {
                pending_host_service::PendingHostService::stop_during_prepare(move || {
                    weak.upgrade().unwrap().request_shutdown()
                })
            } else {
                Default::default()
            });
            coordinator.set_host_services(service.clone());
            let process = _fixture_source([if view {
                "--request-launch-on-view"
            } else {
                "--request-launch-on-invoke"
            }
            .into()]);
            coordinator
                .register_source(
                    "fixture.extension",
                    process,
                    owner.handle(),
                    fixture_contributions(),
                    Default::default()
                )
                .unwrap();
            let instance = coordinator.instance_id("fixture.extension").unwrap();
            let root_result;
            let view_result;
            if view {
                root_result = None;
                view_result = Some(
                    coordinator
                        .view_event(
                            "fixture.extension",
                            instance,
                            1,
                            "fixture.view",
                            1,
                            nanika_protocol::ViewEvent::Resumed
                        )
                        .unwrap()
                );
            } else {
                root_result = Some(
                    coordinator
                        .invoke(
                            "fixture.extension",
                            instance,
                            1,
                            "fixture.entry",
                            "fixture.run"
                        )
                        .unwrap()
                );
                view_result = None;
            }
            if during_preparation {
                wait_for_review_condition(|| service.prepared());
            } else {
                wait_for_review_condition(|| service.submitted());
            }
            let stopping = coordinator.clone();
            let (done, stopped) = std::sync::mpsc::channel();
            let thread = std::thread::spawn(move || {
                stopping.shutdown();
                let _ = done.send(());
            });
            let stopped_without_service = stopped.recv_timeout(Duration::from_secs(2)).is_ok();
            if !during_preparation {
                let _ = service.complete(Ok(nanika_protocol::HostServiceResponse::Launched));
            }
            thread.join().unwrap();
            assert!(
                stopped_without_service,
                "forced process stop must not wait for a native-service outcome"
            );
            assert_eq!(service.admissions(), usize::from(!during_preparation));
            let error = if let Some(result) = root_result {
                result
                    .recv_timeout(Duration::from_secs(1))
                    .unwrap()
                    .unwrap_err()
            } else {
                view_result
                    .unwrap()
                    .recv_timeout(Duration::from_secs(1))
                    .unwrap()
                    .unwrap_err()
            };
            assert!(
                matches!(
                    error,
                    nanika_host::OperationError::Host {
                        code: nanika_host::OperationErrorCode::ExtensionTerminated,
                        ..
                    }
                ),
                "{error}"
            );
            owner.shutdown();
        }
    }
}

#[test]
fn idle_instance_state_requests_complete_without_query_or_view() {
    let root = std::env::temp_dir().join(format!("nanika-idle-state-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let owner = SearchOwner::spawn(UsageMap::new()).unwrap();
    let coordinator = ExtensionSearchCoordinator::default();
    let mut source = _fixture_source([
        "--state-on-idle".into(),
        format!("--data-root={}", root.display()).into()
    ]);
    source.state_access = Some(nanika_host::ExtensionStateAccess {
        database: root.join("state.db"),
        declaration: serde_json::from_value(serde_json::json!({
            "maxBytes": 512,
            "schema": {"type": "object", "properties": {"id": {"type": "string", "maxLength": 128}}}
        }))
        .unwrap(),
        writable: true
    });
    coordinator
        .register_source(
            "fixture.state",
            source,
            owner.handle(),
            Default::default(),
            Default::default()
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !root.join("state-verified").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let verified = std::fs::read_to_string(root.join("state-verified"));
    coordinator.shutdown();
    owner.shutdown();
    let persisted =
        nanika_storage::ExtensionStateStore::open(&root.join("state.db"), "fixture.state", 512)
            .unwrap()
            .read()
            .unwrap();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(verified.unwrap(), "1");
    assert_eq!(persisted.revision, 1);
    assert_eq!(persisted.value, serde_json::json!({}));
}

fn _fixture_source(
    arguments: impl IntoIterator<Item = std::ffi::OsString>
) -> nanika_host::ExtensionRuntimeSource {
    let arguments: Vec<_> = arguments.into_iter().collect();
    nanika_host::ExtensionRuntimeSource {
        state_access: None,
        localization: None,
        activation: nanika_extension_package::ExtensionActivation::Startup,
        start: Box::new(move || {
            ExtensionProcess::spawn_with(fixture_path(), arguments, ExtensionLimits::default())
                .map(Into::into)
        })
    }
}
