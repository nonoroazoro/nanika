use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nanika_host::RuntimeService;
use nanika_storage::NanikaPaths;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);

#[test]
fn startup_rejects_inventory_before_creating_user_storage() {
    let fixture = Fixture::new();
    let error = RuntimeService::start(
        &fixture.paths,
        &["invalid manifest"],
        fixture.paths.data_root()
    )
    .err()
    .unwrap();
    assert!(matches!(
        error,
        nanika_host::OperationError::Host {
            code: nanika_host::OperationErrorCode::BuiltInInventoryUnavailable,
            detail: Some(_)
        }
    ));
    assert!(!fixture.paths.config_root().exists());
    assert!(!fixture.paths.host_database().exists());
}

#[test]
fn startup_preserves_unreadable_configuration_and_its_original_cause() {
    let fixture = Fixture::new();
    std::fs::write(fixture.paths.config_root(), b"existing user file").unwrap();
    let error = RuntimeService::start(&fixture.paths, &[], fixture.paths.data_root())
        .err()
        .unwrap();
    assert!(matches!(
        error,
        nanika_host::OperationError::Host {
            code: nanika_host::OperationErrorCode::HostConfigurationUnavailable,
            detail: Some(_)
        }
    ));
    assert_eq!(
        std::fs::read(fixture.paths.config_root()).unwrap(),
        b"existing user file"
    );
}

#[test]
fn startup_preserves_unreadable_database_and_its_original_cause() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.paths.data_root()).unwrap();
    std::fs::write(
        fixture.paths.host_database(),
        b"original unreadable database"
    )
    .unwrap();
    let error = RuntimeService::start(&fixture.paths, &[], fixture.paths.data_root())
        .err()
        .unwrap();
    assert!(matches!(
        error,
        nanika_host::OperationError::Host {
            code: nanika_host::OperationErrorCode::HostStorageUnavailable,
            detail: Some(_)
        }
    ));
    assert_eq!(
        std::fs::read(fixture.paths.host_database()).unwrap(),
        b"original unreadable database"
    );
}

#[test]
fn localized_publications_are_bound_to_package_resources_before_search_delivery() {
    let mut fixture = Fixture::new();
    let root = fixture.paths.data_root().join("resources").join(HEALTHY);
    std::fs::create_dir_all(root.join("locales")).unwrap();
    for (locale, text) in [("en", "Run"), ("zh-Hans", "运行")] {
        std::fs::write(
            root.join(format!("locales/{locale}.ftl")),
            format!(
                "run = {text}\nkind = {text}\nalias = {text}\noversized = {}",
                "x".repeat(129)
            )
        )
        .unwrap();
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["localization"] = serde_json::json!({
        "defaultLocale": "en", "resources": {"en": ["locales/en.ftl"], "zh-Hans": ["locales/zh-Hans.ftl"]}
    });
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("localized-action:run").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY)
            && runtime
                .search_warnings()
                .iter()
                .any(|warning| warning.extension_id.as_deref() == Some(DELAYED))
    });
    let snapshot = runtime.latest_snapshot().unwrap();
    let candidate = &snapshot
        .results
        .iter()
        .find(|result| result.candidate.extension_id() == HEALTHY)
        .unwrap()
        .candidate;
    assert_eq!(
        candidate.actions()[0].title,
        nanika_protocol::message("run", [])
    );
    let scope = runtime.localization_scope(HEALTHY).unwrap();
    assert_eq!(scope.extension_id, HEALTHY);
    assert_eq!(
        runtime
            .localization_resources(&scope, snapshot.instances.get(HEALTHY).copied())
            .unwrap()
            .identity,
        scope.identity
    );
    let generation = runtime.begin_query("localized-candidate:run").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let snapshot = runtime.latest_snapshot().unwrap();
    let candidate = &snapshot
        .results
        .iter()
        .find(|result| result.candidate.extension_id() == HEALTHY)
        .unwrap()
        .candidate;
    assert_eq!(candidate.title(), &nanika_protocol::message("run", []));
    assert_eq!(
        candidate.subtitle(),
        Some(&nanika_protocol::CandidateSubtitle::Label(
            nanika_protocol::message("kind", [])
        ))
    );
    for query in [
        "localized-action:missing",
        "localized-action:oversized",
        "localized-candidate:missing"
    ] {
        let generation = runtime.begin_query(query).unwrap();
        wait_until(|| {
            runtime
                .latest_snapshot()
                .is_some_and(|snapshot| snapshot.generation == generation)
                && runtime
                    .search_warnings()
                    .iter()
                    .any(|warning| warning.extension_id.as_deref() == Some(HEALTHY))
        });
        assert!(!has_result(&runtime, generation, HEALTHY));
    }
    let generation = runtime.begin_query("recovered").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY) && has_result(&runtime, generation, DELAYED)
    });
    fixture.stop(runtime);
}

#[test]
fn localization_reads_bind_package_contents_and_live_instance_authority() {
    let mut fixture = Fixture::new();
    for (index, id) in [HEALTHY, DELAYED].iter().enumerate() {
        let root = fixture.paths.data_root().join("resources").join(id);
        std::fs::create_dir_all(root.join("locales")).unwrap();
        for locale in ["en", "zh-Hans"] {
            std::fs::write(
                root.join(format!("locales/{locale}.ftl")),
                format!("title = Package {index} {locale}")
            )
            .unwrap();
        }
        let mut manifest: serde_json::Value =
            serde_json::from_str(&fixture.manifests[index]).unwrap();
        manifest["localization"] = serde_json::json!({
            "defaultLocale":"en",
            "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}
        });
        fixture.manifests[index] = manifest.to_string();
    }
    let runtime = fixture.start();
    wait_until(|| {
        runtime
            .extension_info()
            .iter()
            .all(|info| info.state == nanika_host::RuntimeExtensionState::Ready)
    });
    let info = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == HEALTHY)
        .unwrap();
    let scope = info.resource_scope.unwrap();
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let retained = runtime
        .localization_resources(&scope, Some(instance))
        .unwrap();
    assert_eq!(retained.identity, scope.identity);
    assert_eq!(
        runtime
            .localization_resources(&scope, runtime.instance_id(DELAYED))
            .err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::LocalizationInstanceRetired
        ))
    );
    let mut wrong_package = scope.clone();
    wrong_package.extension_id = DELAYED.into();
    assert_eq!(
        runtime.localization_resources(&wrong_package, None).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::LocalizationPackageChanged
        ))
    );
    wrong_package.extension_id = "com.example.missing".into();
    assert_eq!(
        runtime.localization_resources(&wrong_package, None).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::LocalizationResourcesUnavailable
        ))
    );
    for identity in ["0".repeat(64), "A".repeat(64), "../locales/en.ftl".into()] {
        let mut wrong_identity = scope.clone();
        wrong_identity.identity = identity;
        let failure = runtime
            .localization_resources(&wrong_identity, Some(instance))
            .err()
            .unwrap();
        let expected = if wrong_identity.identity == "0".repeat(64) {
            nanika_host::OperationErrorCode::LocalizationPackageChanged
        } else {
            nanika_host::OperationErrorCode::LocalizationScopeInvalid
        };
        assert!(
            matches!(failure, nanika_host::OperationError::Host { code, .. } if code == expected)
        );
    }
    std::fs::remove_file(
        fixture
            .paths
            .data_root()
            .join(format!("resources/{HEALTHY}/locales/en.ftl"))
    )
    .unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &retained,
        &runtime
            .localization_resources(&scope, Some(instance))
            .unwrap()
    ));
    runtime
        .set_extension_enabled(HEALTHY, false)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert_eq!(
        runtime.localization_resources(&scope, Some(instance)).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::LocalizationInstanceRetired
        ))
    );
    assert!(std::sync::Arc::ptr_eq(
        &retained,
        &runtime.localization_resources(&scope, None).unwrap()
    ));
    runtime
        .set_extension_enabled(HEALTHY, true)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    wait_until(|| {
        runtime
            .instance_id(HEALTHY)
            .is_some_and(|current| current != instance)
    });
    assert_eq!(
        runtime.localization_resources(&scope, Some(instance)).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::LocalizationInstanceRetired
        ))
    );
    assert!(std::sync::Arc::ptr_eq(
        &retained,
        &runtime
            .localization_resources(&scope, runtime.instance_id(HEALTHY))
            .unwrap()
    ));
    fixture.stop(runtime);
    assert!(
        retained
            .locales
            .values()
            .all(|locale| !locale.sources.is_empty())
    );
}

const WAIT: Duration = Duration::from_secs(5);
const HEALTHY: &str = "nanika.application";
const DELAYED: &str = "nanika.script";

struct Fixture {
    paths: NanikaPaths,
    binary: PathBuf,
    manifests: Vec<String>
}

impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let name = format!(
            "nanika-runtime-fixture-{}-{unique}-{sequence}",
            std::process::id()
        );
        let root = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&root).unwrap();
        let binary = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(env!("CARGO_BIN_EXE_nanika-extension-fixture"), &binary).unwrap();
        let target = nanika_platform::target_triple();
        let manifests = [HEALTHY, DELAYED].map(|id| {
            serde_json::json!({
                "format": "nanika-extension",
                "name": "Test Extension", "icon": "assets/icon.png",
        "manifestVersion": 1,
                "id": id,
                "version": "0.1.0",
                "hostApi": "^0.1",
                "targets": {
                    target: {
                        "entrypoint": format!("bin/{target}/{name}{}", std::env::consts::EXE_SUFFIX)
                    }
                },
                "runtime": { "protocol": "nanika", "protocolVersion": 1 },
                "contributes": {
                    "rootSearch": {"mode": "query"},
                    "configuration": {
                        "title": "Fixture",
                        "properties": {
                            "fixture.enabled": {
                                "type": "boolean",
                                "title": "Enabled",
                                "persistence": "beforeApply", "default": true
                            }
                        }
                    }
                }
            })
            .to_string()
        });
        let paths = NanikaPaths::from_home(&root);
        for id in [HEALTHY, DELAYED] {
            std::fs::create_dir_all(paths.extension_data_root(id).unwrap()).unwrap();
        }
        Self {
            paths,
            binary,
            manifests: manifests.into()
        }
    }

    fn operation_root(&self, operation: &str) -> PathBuf {
        // Invocation markers end in a sequence number, which is not part of
        // the owning extension identity.
        let id = [HEALTHY, DELAYED, "com.example.lifecycle"]
            .into_iter()
            .find(|id| operation.contains(id))
            .unwrap_or(HEALTHY);
        let root = self.paths.extension_data_root(id).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn block(&self, operation: &str) {
        std::fs::write(
            self.operation_root(operation)
                .join(format!("{operation}.block")),
            b"block"
        )
        .unwrap();
    }

    fn release(&self, operation: &str) {
        std::fs::remove_file(
            self.operation_root(operation)
                .join(format!("{operation}.block"))
        )
        .unwrap();
    }

    fn entered(&self, operation: &str) -> bool {
        self.operation_root(operation)
            .join(format!("{operation}.entered"))
            .exists()
    }

    fn start(&self) -> std::sync::Arc<RuntimeService> {
        let paths = self.paths.clone();
        let manifests = self.manifests.clone();
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let sources = manifests.iter().map(String::as_str).collect::<Vec<_>>();
            let _ = sender.send(RuntimeService::start(
                &paths,
                &sources,
                &paths.data_root().join("resources")
            ));
        });
        let result = receiver.recv_timeout(WAIT);
        if result.is_err() {
            self.release_all();
            thread.join().unwrap();
        }
        result
            .expect("one pending extension must not block runtime startup")
            .expect("runtime starts")
    }

    fn stop(&self, runtime: std::sync::Arc<RuntimeService>) {
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            runtime.shutdown();
            drop(runtime);
            let _ = sender.send(());
        });
        let result = receiver.recv_timeout(WAIT);
        // Release the fixture on regression so a failing test never strands a process.
        self.release_all();
        thread.join().unwrap();
        result.expect("shutdown must interrupt pending extension requests");
    }

    fn release_all(&self) {
        for entry in std::fs::read_dir(self.paths.extension_data_dir())
            .unwrap()
            .flatten()
            .flat_map(|directory| std::fs::read_dir(directory.path()).unwrap().flatten())
        {
            if entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "block")
            {
                std::fs::remove_file(entry.path()).unwrap();
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.release_all();
        let _ = std::fs::remove_dir_all(self.paths.config_root().parent().unwrap());
        std::fs::remove_file(&self.binary).unwrap();
    }
}

#[track_caller]
fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "fixture condition was not observed"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn has_result(runtime: &RuntimeService, generation: u64, extension_id: &str) -> bool {
    runtime.latest_snapshot().is_some_and(|snapshot| {
        snapshot.generation == generation
            && snapshot
                .results
                .iter()
                .any(|result| result.candidate.extension_id() == extension_id)
    })
}

#[test]
fn pending_initialization_is_isolated_and_late_worker_uses_latest_query() {
    let fixture = Fixture::new();
    let operation = format!("initialize-{DELAYED}");
    fixture.block(&operation);
    let runtime = fixture.start();
    wait_until(|| fixture.entered(&operation));
    let first = runtime.begin_query("first").unwrap();
    wait_until(|| has_result(&runtime, first, HEALTHY));
    assert!(!has_result(&runtime, first, DELAYED));

    let latest = runtime.begin_query("latest").unwrap();
    wait_until(|| has_result(&runtime, latest, HEALTHY));
    fixture.release(&operation);
    wait_until(|| has_result(&runtime, latest, DELAYED));
    assert!(
        runtime
            .latest_snapshot()
            .unwrap()
            .results
            .iter()
            .all(|result| result.candidate.title() == &"latest".into())
    );
    fixture.stop(runtime);
}

#[test]
fn query_failure_is_a_local_warning_and_healthy_results_remain_usable() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let first = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, first, HEALTHY) && has_result(&runtime, first, DELAYED));
    std::fs::write(
        fixture
            .paths
            .extension_data_root(DELAYED)
            .unwrap()
            .join(format!("fail-search-{DELAYED}")),
        b"fail"
    )
    .unwrap();
    let generation = runtime.begin_query("failure").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY)
            && runtime
                .search_warnings()
                .iter()
                .any(|warning| warning.extension_id.as_deref() == Some(DELAYED))
    });
    assert!(runtime.storage_failure().is_none());
    assert!(!has_result(&runtime, generation, DELAYED));
    assert!(runtime.search_warnings().iter().any(
        |warning| matches!(&warning.error, nanika_host::OperationError::Extension { error }
                if error.error.code == "fixture_query_failure"
                    && error.error.message == "fixture query failed with an internal cause".into())
    ));
    runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.entry",
            "fixture.run",
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    fixture.stop(runtime);
}

#[test]
fn shutdown_interrupts_initialization() {
    let fixture = Fixture::new();
    let operation = format!("initialize-{DELAYED}");
    fixture.block(&operation);
    let runtime = fixture.start();
    wait_until(|| fixture.entered(&operation));
    fixture.stop(runtime);
}

#[test]
fn shutdown_interrupts_a_pending_configuration_update() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, DELAYED));
    let operation = format!("update-configuration-{DELAYED}");
    fixture.block(&operation);
    runtime
        .save_configuration(
            DELAYED,
            &operation,
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        )
        .unwrap();
    wait_until(|| fixture.entered(&operation));
    fixture.stop(runtime);
}

#[test]
fn inline_configuration_requires_the_current_instance_and_configuration_revision() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let revision = runtime
        .extension_configurations()
        .into_iter()
        .find(|configuration| configuration.extension_id == HEALTHY)
        .unwrap()
        .revision;
    for (owner, version) in [(instance + 1, revision), (instance, revision + 1)] {
        assert!(
            runtime
                .save_instance_configuration(
                    HEALTHY,
                    owner,
                    version,
                    "fixture.enabled".into(),
                    false.into(),
                    std::sync::Arc::new(|_| {})
                )
                .is_err()
        );
    }
    let outcome = runtime
        .save_instance_configuration(
            HEALTHY,
            instance,
            revision,
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(outcome.error.is_none());
    assert_eq!(outcome.saved["fixture.enabled"], false);
    assert!(
        runtime
            .save_instance_configuration(
                HEALTHY,
                instance,
                revision,
                "fixture.enabled".into(),
                true.into(),
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    let configuration = runtime
        .extension_configurations()
        .into_iter()
        .find(|configuration| configuration.extension_id == HEALTHY)
        .unwrap();
    assert_eq!(configuration.saved["fixture.enabled"], false);
    fixture.stop(runtime);
}

#[test]
fn zero_extension_host_is_ready_without_an_initialization_barrier() {
    let mut fixture = Fixture::new();
    fixture.manifests.clear();
    let runtime = fixture.start();
    let generation = runtime.begin_query("empty").unwrap();
    wait_until(|| {
        runtime
            .latest_snapshot()
            .is_some_and(|snapshot| snapshot.generation == generation)
    });
    assert!(runtime.latest_snapshot().unwrap().results.is_empty());
    fixture.stop(runtime);
}

#[test]
fn queries_continue_while_configuration_application_is_pending() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let receipt = runtime
        .save_configuration(
            HEALTHY,
            "deferred-settings",
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        )
        .unwrap();
    wait_until(|| fixture.entered("deferred-settings"));
    // The fixture withholds ConfigurationApplied until it can service the next query.
    let generation = runtime.begin_query("after save").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    assert!(receipt.wait().unwrap().error.is_none());
    fixture.stop(runtime);
}

#[test]
fn settings_save_returns_before_application_and_keeps_configuration_readable() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    fixture.block("settings-save");
    let owner = std::sync::Arc::clone(&runtime);
    let (sent, received) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        sent.send(owner.save_configuration(
            HEALTHY,
            "settings-save",
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        ))
        .unwrap();
    });
    wait_until(|| fixture.entered("settings-save"));
    let receipt = received.recv_timeout(WAIT).unwrap().unwrap();

    thread.join().unwrap();
    assert_eq!(
        runtime
            .extension_configurations()
            .into_iter()
            .find(|entry| entry.extension_id == HEALTHY)
            .unwrap()
            .values["fixture.enabled"],
        false
    );
    fixture.release("settings-save");
    assert!(receipt.wait().unwrap().error.is_none());

    runtime.shutdown();
}

#[test]
fn settings_distinguishes_validation_failure_from_saved_application_failure() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("fail-settings-rejected"),
        b"reject"
    )
    .unwrap();
    let outcome = runtime
        .save_configuration(
            HEALTHY,
            "settings-rejected",
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(matches!(
        outcome.error.as_ref(),
        Some(nanika_host::ConfigurationSaveError::SavedButNotApplied { cause })
            if cause.to_string().contains("fixture could not apply configuration")
    ));
    let info = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == HEALTHY)
        .unwrap();
    assert_eq!(info.state, nanika_host::RuntimeExtensionState::Ready);
    assert!(info.lifecycle_error.is_none());
    let invalid = runtime.save_configuration(
        HEALTHY,
        "settings-invalid",
        "fixture.enabled".to_owned(),
        serde_json::json!("invalid"),
        std::sync::Arc::new(|_| {})
    );
    assert!(
        matches!(invalid.unwrap_err(), nanika_host::ConfigurationSaveError::Rejected { cause }
        if matches!(*cause, nanika_host::OperationError::Host { code: nanika_host::OperationErrorCode::InvalidConfiguration, .. }))
    );
    assert_eq!(
        runtime
            .extension_configurations()
            .into_iter()
            .find(|entry| entry.extension_id == HEALTHY)
            .unwrap()
            .values["fixture.enabled"],
        false
    );
    fixture.stop(runtime);
    let reopened = fixture.start();
    assert_eq!(
        reopened
            .extension_configurations()
            .into_iter()
            .find(|entry| entry.extension_id == HEALTHY)
            .unwrap()
            .values["fixture.enabled"],
        false
    );
    fixture.stop(reopened);
}

#[test]
fn shutdown_completes_a_waiting_settings_save() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    fixture.block("settings-pending");
    let owner = std::sync::Arc::clone(&runtime);
    let (sent, received) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        sent.send(owner.save_configuration(
            HEALTHY,
            "settings-pending",
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        ))
        .unwrap();
    });
    wait_until(|| fixture.entered("settings-pending"));
    runtime.shutdown();
    assert!(
        received
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap()
            .wait()
            .unwrap()
            .error
            .is_some()
    );
    thread.join().unwrap();
}

#[test]
fn static_catalog_does_not_activate_on_demand_processes_and_success_is_recorded_without_ui() {
    for activation in ["startup", "onDemand"] {
        let mut fixture = Fixture::new();
        fixture.manifests.truncate(1);
        let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
        manifest["activation"] = activation.into();
        manifest["contributes"]
            .as_object_mut()
            .unwrap()
            .remove("rootSearch");
        manifest["contributes"]["commands"] = serde_json::json!([{
            "command": "fixture.entry",
            "action": nanika_protocol::Action::primary(nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Run"), "title": "Fixture command", "description": "A static command"
        }]);
        fixture.manifests[0] = manifest.to_string();
        let initializing = format!("initialize-{HEALTHY}");
        let runtime = fixture.start();
        let info = runtime.extension_info();
        assert_eq!(info.len(), 1);
        assert_eq!(info[0].id, HEALTHY);
        assert_eq!(info[0].name, "Test Extension".into());
        assert_eq!(
            serde_json::to_value(&info[0]).unwrap()["icon"],
            "assets/icon.png"
        );
        let generation = runtime.begin_query("fixture").unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        runtime.prepare_visible_entries(&runtime.latest_snapshot().unwrap(), 10);
        if activation == "startup" {
            wait_until(|| fixture.entered(&initializing));
        } else {
            // A configuration acknowledgement fences the dormant worker after its
            // preparation hint, proving neither event started the process.
            runtime
                .save_configuration(
                    HEALTHY,
                    "dormant-config",
                    "fixture.enabled".to_owned(),
                    serde_json::json!(false),
                    std::sync::Arc::new(|_| {})
                )
                .unwrap()
                .wait()
                .unwrap();
            assert!(!fixture.entered(&initializing));
        }
        let old_instance = runtime.instance_id(HEALTHY).unwrap();
        runtime
            .set_extension_enabled(HEALTHY, false)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        assert!(!has_result(&runtime, generation, HEALTHY));
        runtime
            .set_extension_enabled(HEALTHY, true)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        assert_ne!(runtime.instance_id(HEALTHY), Some(old_instance));
        if activation == "onDemand" {
            assert!(!fixture.entered(&initializing));
            assert_eq!(
                runtime.extension_info()[0].state,
                nanika_host::RuntimeExtensionState::Dormant
            );
        }
        let completion = runtime
            .invoke_with_usage(
                &runtime.latest_snapshot().unwrap(),
                HEALTHY,
                "fixture.entry",
                nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "fixture",
                nanika_protocol::ActionInvocation::Default
            )
            .unwrap();
        assert!(matches!(
            completion.outcome,
            nanika_host::ExtensionInvocationOutcome::Completed { .. }
        ));
        assert!(fixture.entered(&initializing));
        // Explicit shutdown must work while another owner still holds the runtime.
        let other_owner = std::sync::Arc::clone(&runtime);
        runtime.shutdown();
        assert!(
            runtime
                .invoke(
                    &runtime.latest_snapshot().unwrap(),
                    HEALTHY,
                    "fixture.entry",
                    nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    nanika_protocol::ActionInvocation::Default,
                )
                .is_err()
        );
        let (storage, stored) =
            nanika_storage::SearchStorageWorker::spawn(fixture.paths.host_database()).unwrap();
        assert_eq!(stored.usage.len(), 1);
        assert_eq!(stored.usage[0].execution_count, 1);
        assert_eq!(stored.input_history, ["fixture"]);
        storage.shutdown();
        drop(other_owner);
        drop(runtime);
    }
}

#[test]
fn explicit_shutdown_interrupts_initialization_with_a_retained_runtime_owner() {
    let fixture = Fixture::new();
    let operation = format!("initialize-{DELAYED}");
    fixture.block(&operation);
    let runtime = fixture.start();
    wait_until(|| fixture.entered(&operation));
    let owner = std::sync::Arc::clone(&runtime);
    let (sent, received) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        owner.shutdown();
        sent.send(()).unwrap();
    });
    if received.recv_timeout(WAIT).is_err() {
        fixture.release_all();
        panic!("explicit shutdown must not depend on dropping the last Arc");
    }
    thread.join().unwrap();
    drop(runtime);
}

#[test]
fn recording_failure_preserves_the_completed_view_and_its_close_contract() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]
        .as_object_mut()
        .unwrap()
        .remove("rootSearch");
    manifest["contributes"]["views"] = serde_json::json!([{
        "id": "fixture.view", "title": "Fixture view", "description": "A static view"
    }]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));

    // Fail the real storage transaction after the extension succeeds, without
    // changing permissions or replacing a live database on either platform.
    let database = rusqlite::Connection::open(fixture.paths.host_database()).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER reject_usage BEFORE INSERT ON usage_stats
         BEGIN SELECT RAISE(ABORT, 'fixture recording failure'); END;"
        )
        .unwrap();
    let invoking = format!("invoke-{HEALTHY}-1");
    fixture.block(&invoking);
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    let action_runtime = std::sync::Arc::clone(&runtime);
    let (sent, received) = mpsc::sync_channel(1);
    let action = std::thread::spawn(move || {
        sent.send(action_runtime.invoke_with_usage(
            &action_runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            "fixture",
            nanika_protocol::ActionInvocation::Default
        ))
        .unwrap();
    });
    // Static views can be listed before process initialization. Start the measured
    // interval only after the extension has received this invocation.
    wait_until(|| fixture.entered(&invoking));
    fixture.release(&invoking);
    let completion = received.recv_timeout(Duration::from_secs(1));
    // Always unlock before asserting so a regression cannot hang fixture shutdown.
    database.execute_batch("ROLLBACK").unwrap();
    action.join().unwrap();
    let completion = completion
        .expect("navigation completion must not await the database writer")
        .unwrap();
    wait_until(|| runtime.storage_failure().is_some());
    assert!(
        runtime
            .storage_failure()
            .unwrap()
            .source()
            .contains("fixture recording failure")
    );
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect:
            nanika_protocol::NavigationEffect::Push {
                view_id, revision, ..
            },
        ..
    } = completion.outcome
    else {
        panic!("recording failure must preserve the created view");
    };
    runtime
        .close_view(
            HEALTHY,
            runtime.instance_id(HEALTHY).unwrap(),
            generation,
            &view_id,
            revision
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert!(
        runtime
            .close_view(
                HEALTHY,
                runtime.instance_id(HEALTHY).unwrap(),
                generation,
                &view_id,
                revision
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err(),
        "the first close must release the live view"
    );
    // The fixture deliberately installed a trigger; inspect through its connection.
    // Opening a new owner must reject schemas with additional objects.
    for table in ["usage_stats", "input_history"] {
        let rows: i64 = database
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0, "recording must roll back atomically");
    }
    drop(database);
    fixture.stop(runtime);
}

#[test]
fn restricted_candidates_stay_searchable_but_enforce_execution_policy() {
    use nanika_protocol::ActionInvocation;
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let runtime = fixture.start();
    for (query, accepted) in [
        ("explicit-only", ActionInvocation::Explicit),
        ("confirm-action", ActionInvocation::Confirmed)
    ] {
        let generation = runtime.begin_query(query).unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        let invoke = |invocation| {
            runtime.invoke(
                &runtime.latest_snapshot().unwrap(),
                HEALTHY,
                "fixture.entry",
                "fixture.run",
                invocation
            )
        };
        assert!(invoke(ActionInvocation::Default).is_err());
        if query == "confirm-action" {
            assert!(invoke(ActionInvocation::Explicit).is_err());
        }
        let outcome = invoke(accepted)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        assert!(matches!(
            outcome,
            nanika_host::ExtensionInvocationOutcome::Completed { .. }
        ));
    }
    fixture.stop(runtime);
}

fn _command_fixture(dynamic: bool) -> (Fixture, nanika_protocol::Action) {
    use nanika_protocol::{Action, ActionStyle, COMMAND_EXECUTE_ACTION_ID};
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    let mut action = Action::primary(COMMAND_EXECUTE_ACTION_ID, "Empty");
    action.allow_default_execution = false;
    action.style = ActionStyle::Destructive;
    action.confirmation_title = Some("Empty now?".into());
    if !dynamic {
        manifest["contributes"]
            .as_object_mut()
            .unwrap()
            .remove("rootSearch");
    }
    manifest["contributes"]["commands"] = serde_json::json!([{
        "command": "fixture.entry", "title": "Fixture command", "description": "A static command",
        "action": action,
    }]);
    fixture.manifests[0] = manifest.to_string();
    (fixture, action)
}

#[test]
fn query_command_changes_apply_without_a_new_query() {
    use nanika_protocol::{ActionInvocation, COMMAND_EXECUTE_ACTION_ID};
    let (fixture, _) = _command_fixture(true);
    let runtime = fixture.start();
    wait_until(|| runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready);
    let generation = runtime.begin_query("fixture").unwrap();
    let visible = |confirmation: Option<bool>| {
        runtime.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation
                && snapshot.pending_extensions.is_empty()
                && snapshot
                    .results
                    .iter()
                    .find(|result| result.candidate.entry_id() == "fixture.entry")
                    .map(|result| result.candidate.actions()[0].confirmation_title.is_some())
                    == confirmation
        })
    };
    wait_until(|| visible(Some(true)));
    runtime
        .save_command_preference(HEALTHY, "fixture.entry", None, Some(false))
        .unwrap();
    wait_until(|| visible(Some(false)));
    let direct = runtime.latest_snapshot().unwrap();
    runtime
        .save_command_preference(HEALTHY, "fixture.entry", None, Some(true))
        .unwrap();
    assert!(
        runtime
            .invoke(
                &direct,
                HEALTHY,
                "fixture.entry",
                COMMAND_EXECUTE_ACTION_ID,
                ActionInvocation::Default
            )
            .is_err()
    );
    wait_until(|| visible(Some(true)));
    let before_hide = runtime.latest_snapshot().unwrap();
    runtime
        .save_command_preference(HEALTHY, "fixture.entry", Some(false), None)
        .unwrap();
    assert!(
        runtime
            .invoke(
                &before_hide,
                HEALTHY,
                "fixture.entry",
                COMMAND_EXECUTE_ACTION_ID,
                ActionInvocation::Confirmed
            )
            .is_err()
    );
    wait_until(|| visible(None));
    runtime
        .save_command_preference(HEALTHY, "fixture.entry", Some(true), None)
        .unwrap();
    wait_until(|| visible(Some(true)));
    fixture.stop(runtime);
}

#[test]
fn confirmed_command_runs_when_opt_out_cannot_be_saved() {
    let (fixture, _) = _command_fixture(false);
    let store = nanika_config::ConfigStore::open(
        fixture.paths.config_root(),
        fixture.paths.config_backups_dir()
    )
    .unwrap();
    let path = store.extension_configuration_file(HEALTHY).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ malformed").unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    _confirm_without_persisting(&runtime);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{ malformed");
    fixture.stop(runtime);
}

#[test]
fn confirmed_command_runs_during_another_settings_write() {
    let (fixture, _) = _command_fixture(false);
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let receipt = runtime
        .save_configuration(
            HEALTHY,
            "deferred-settings",
            "fixture.enabled".to_owned(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        )
        .unwrap();
    wait_until(|| fixture.entered("deferred-settings"));
    _confirm_without_persisting(&runtime);
    assert!(receipt.wait().unwrap().error.is_none());
    fixture.stop(runtime);
}

fn _confirm_without_persisting(runtime: &RuntimeService) {
    use nanika_protocol::{ActionInvocation, COMMAND_EXECUTE_ACTION_ID};
    let completion = runtime
        .invoke_with_usage_and_options(
            &runtime.latest_snapshot().unwrap(),
            nanika_host::RuntimeInvocation {
                extension_id: HEALTHY,
                entry_id: "fixture.entry",
                action_id: COMMAND_EXECUTE_ACTION_ID,
                query_context: "fixture",
                invocation: ActionInvocation::Confirmed,
                disable_confirmation: true
            }
        )
        .unwrap();
    assert!(matches!(
        completion.outcome,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    assert!(runtime.extension_commands()[HEALTHY][0].require_confirmation);
}

#[test]
fn static_command_preserves_confirmation_policy_through_runtime_dispatch() {
    use nanika_protocol::{ActionInvocation, COMMAND_EXECUTE_ACTION_ID};
    let (fixture, mut action) = _command_fixture(false);
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let snapshot = runtime.latest_snapshot().unwrap();
    let candidate = &snapshot.results[0].candidate;
    action.confirmation_skippable = true;
    assert_eq!(candidate.actions(), &[action]);
    let invoke = |invocation| {
        runtime.invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.entry",
            COMMAND_EXECUTE_ACTION_ID,
            invocation
        )
    };
    assert!(invoke(ActionInvocation::Default).is_err());
    assert!(invoke(ActionInvocation::Explicit).is_err());
    assert!(matches!(
        invoke(ActionInvocation::Confirmed)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap(),
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    fixture.stop(runtime);
}

#[test]
fn confirmation_rejects_a_replaced_snapshot_within_the_same_generation() {
    use nanika_protocol::ActionInvocation;
    let fixture = Fixture::new();
    let initializing = format!("initialize-{DELAYED}");
    fixture.block(&initializing);
    let runtime = fixture.start();
    wait_until(|| fixture.entered(&initializing));
    let generation = runtime.begin_query("confirm-action").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let reviewed = runtime.latest_snapshot().unwrap();

    // A late contributor replaces the runtime snapshot while a WebView may still
    // be displaying the previous revision awaiting channel acknowledgement.
    fixture.release(&initializing);
    wait_until(|| has_result(&runtime, generation, DELAYED));
    let current = runtime.latest_snapshot().unwrap();
    assert_eq!(reviewed.generation, current.generation);
    assert!(!std::sync::Arc::ptr_eq(&reviewed, &current));
    let rejected = runtime.invoke_with_usage(
        &reviewed,
        HEALTHY,
        "fixture.entry",
        "fixture.run",
        "confirm-action",
        ActionInvocation::Confirmed
    );
    assert!(matches!(
        rejected,
        Err(nanika_host::OperationError::Host {
            code: nanika_host::OperationErrorCode::SearchChanged,
            ..
        })
    ));
    let stored = nanika_storage::HostDatabase::open(fixture.paths.host_database()).unwrap();
    assert!(stored.load_usage().unwrap().is_empty());
    drop(stored);

    let completion = runtime
        .invoke_with_usage(
            &current,
            HEALTHY,
            "fixture.entry",
            "fixture.run",
            "confirm-action",
            ActionInvocation::Confirmed
        )
        .unwrap();
    assert!(matches!(
        completion.outcome,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    fixture.stop(runtime);
}

#[test]
fn installed_extensions_share_disablement_configuration_and_reenable_contracts() {
    for external in [false, true] {
        for configurable in [false, true] {
            let mut fixture = Fixture::new();
            fixture.manifests.truncate(1);
            let id = if external {
                "com.example.lifecycle"
            } else {
                HEALTHY
            };
            let mut manifest: serde_json::Value =
                serde_json::from_str(&fixture.manifests[0]).unwrap();
            manifest["id"] = serde_json::json!(id);
            if !configurable {
                manifest["contributes"]
                    .as_object_mut()
                    .unwrap()
                    .remove("configuration");
            }
            fixture.manifests[0] = manifest.to_string();
            if external {
                let installed = fixture.paths.packages_dir().join(id).join("0.1.0");
                let entrypoint =
                    manifest["targets"][nanika_platform::target_triple()]["entrypoint"]
                        .as_str()
                        .unwrap();
                let program = installed.join(entrypoint);
                std::fs::create_dir_all(program.parent().unwrap()).unwrap();
                std::fs::copy(&fixture.binary, &program).unwrap();
                std::fs::write(installed.join("manifest.jsonc"), manifest.to_string()).unwrap();
                let relative_install = std::path::PathBuf::from(id).join("0.1.0");
                nanika_storage::HostDatabase::open(fixture.paths.host_database())
                    .unwrap()
                    .install_external_extension(id, "0.1.0", &relative_install, "fixture-digest")
                    .unwrap();
                fixture.manifests.clear();
            }
            let store = nanika_config::ConfigStore::open(
                fixture.paths.config_root(),
                fixture.paths.config_backups_dir()
            )
            .unwrap();
            let mut registry = nanika_config::ExtensionRegistryTransaction::begin(&store).unwrap();
            registry.set_enabled(id, false);
            registry.save().unwrap();
            drop(registry);
            let initializing = format!("initialize-{id}");
            fixture.block(&initializing);
            let runtime = fixture.start();
            assert_eq!(runtime.extension_info().len(), 1);
            let info = &runtime.extension_info()[0];
            assert_eq!(info.id, id);
            assert!(!info.enabled);
            assert!(info.configuration_error.is_none());
            let generation = runtime.begin_query("fixture").unwrap();
            wait_until(|| {
                runtime
                    .latest_snapshot()
                    .is_some_and(|snapshot| snapshot.generation == generation)
            });
            assert!(runtime.latest_snapshot().unwrap().results.is_empty());
            assert!(!fixture.entered(&initializing));
            assert_eq!(
                runtime.extension_configurations().len(),
                usize::from(configurable)
            );
            if configurable {
                let receipt = runtime
                    .save_configuration(
                        id,
                        "disabled-settings",
                        "fixture.enabled".to_owned(),
                        serde_json::json!(false),
                        std::sync::Arc::new(|_| {})
                    )
                    .unwrap();
                let outcome = receipt.wait().unwrap();
                assert!(outcome.error.is_none());
                assert!(outcome.effective.is_none());
            }
            fixture.stop(runtime);
            let database =
                nanika_storage::HostDatabase::open(fixture.paths.host_database()).unwrap();
            assert!(database.extension(id).unwrap().is_some());
            drop(database);
            // The public management operation must accept either provenance.
            nanika_extension_package::set_extension_enabled(id, true, &fixture.paths, &store)
                .unwrap();
            assert!(
                nanika_config::ExtensionRegistryConfig::load(&store)
                    .unwrap()
                    .is_enabled(id)
            );
            let runtime = fixture.start();
            assert!(runtime.extension_info()[0].enabled);
            let generation = runtime.begin_query("fixture").unwrap();
            wait_until(|| has_result(&runtime, generation, id));
            if configurable {
                assert_eq!(
                    runtime.extension_configurations()[0].values["fixture.enabled"],
                    serde_json::json!(false)
                );
            }
            fixture.stop(runtime);
            nanika_extension_package::set_extension_enabled(id, false, &fixture.paths, &store)
                .unwrap();
            let runtime = fixture.start();
            assert!(!runtime.extension_info()[0].enabled);
            let mut previous = None;
            for _ in 0..2 {
                runtime
                    .set_extension_enabled(id, true)
                    .unwrap()
                    .recv_timeout(WAIT)
                    .unwrap()
                    .unwrap();
                let generation = runtime.begin_query("fixture").unwrap();
                wait_until(|| has_result(&runtime, generation, id));
                let identity = runtime.instance_id(id).unwrap();
                assert_ne!(Some(identity), previous);
                previous = Some(identity);
                runtime
                    .set_extension_enabled(id, false)
                    .unwrap()
                    .recv_timeout(WAIT)
                    .unwrap()
                    .unwrap();
                assert!(!has_result(&runtime, generation, id));
                assert!(runtime.instance_id(id).is_none());
                assert!(runtime.extension_info()[0].lifecycle_error.is_none());
            }
            runtime.shutdown();
            runtime.shutdown();
            drop(runtime);
            assert!(
                !nanika_config::ExtensionRegistryConfig::load(&store)
                    .unwrap()
                    .is_enabled(id)
            );
        }
    }
}

#[test]
fn malformed_configuration_keeps_extensions_running_and_is_saved_only_after_editing() {
    let fixture = Fixture::new();
    let store = nanika_config::ConfigStore::open(
        fixture.paths.config_root(),
        fixture.paths.config_backups_dir()
    )
    .unwrap();
    let path = store.extension_configuration_file(HEALTHY).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{ malformed").unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY) && has_result(&runtime, generation, DELAYED)
    });
    assert!(
        runtime
            .extension_info()
            .iter()
            .all(|info| info.configuration_error.is_none())
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ malformed");
    assert_eq!(
        runtime
            .extension_configurations()
            .iter()
            .find(|item| item.extension_id == HEALTHY)
            .unwrap()
            .values["fixture.enabled"],
        true
    );
    let outcome = runtime
        .save_configuration(
            HEALTHY,
            "repair-settings",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(
        matches!(
            outcome.error,
            Some(nanika_host::ConfigurationSaveError::SaveFailed { detail: _ })
        ),
        "{:?}",
        outcome.error
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ malformed");
    runtime.shutdown();

    let recovery_fixture = Fixture::new();
    let recovery_store = nanika_config::ConfigStore::open(
        recovery_fixture.paths.config_root(),
        recovery_fixture.paths.config_backups_dir()
    )
    .unwrap();
    let recovery_path = recovery_store
        .extension_configuration_file(HEALTHY)
        .unwrap();
    std::fs::create_dir_all(recovery_path.parent().unwrap()).unwrap();
    std::fs::write(
        &recovery_path,
        r#"{"formatVersion":1,"values":{"fixture.enabled":"wrong"}}"#
    )
    .unwrap();
    let runtime = recovery_fixture.start();
    assert_eq!(
        runtime
            .extension_configurations()
            .iter()
            .find(|item| item.extension_id == HEALTHY)
            .unwrap()
            .values["fixture.enabled"],
        true
    );
    let outcome = runtime
        .save_configuration(
            HEALTHY,
            "repair-invalid-option",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    assert_eq!(
        recovery_store
            .load::<nanika_config::ExtensionConfigurationFile>(&recovery_path)
            .unwrap()
            .values["fixture.enabled"],
        false
    );
    runtime.shutdown();
}

#[test]
fn apply_first_preserves_saved_value_until_ack_and_survives_dropped_receipt() {
    let mut fixture = Fixture::new();
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["configuration"]["properties"]["fixture.enabled"]["persistence"] =
        "afterApply".into();
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    fixture.block("apply-first");
    let receipt = runtime
        .save_configuration(
            HEALTHY,
            "apply-first",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap();
    wait_until(|| fixture.entered("apply-first"));
    assert!(
        runtime
            .save_configuration(
                HEALTHY,
                "duplicate",
                "fixture.enabled".into(),
                true.into(),
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    assert_eq!(
        runtime
            .extension_configurations()
            .into_iter()
            .find(|entry| entry.extension_id == HEALTHY)
            .unwrap()
            .saved["fixture.enabled"],
        true
    );
    drop(receipt);
    fixture.release("apply-first");
    wait_until(|| {
        runtime
            .extension_configurations()
            .into_iter()
            .find(|entry| entry.extension_id == HEALTHY)
            .unwrap()
            .saved["fixture.enabled"]
            == false
    });
    fixture.stop(runtime);
}

#[test]
fn progress_does_not_complete_an_operation_even_at_one_hundred_percent() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    fixture.block("progress-settings");
    let (sent, received) = mpsc::channel();
    let receipt = runtime
        .save_configuration(
            HEALTHY,
            "progress-settings",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(move |progress| {
                sent.send(progress).unwrap();
            })
        )
        .unwrap();
    for expected in [0, 1, 2] {
        let progress = received.recv_timeout(WAIT).unwrap();
        assert_eq!(progress.completed, expected);
        assert_eq!(progress.total, Some(2));
    }
    assert!(
        runtime
            .save_configuration(
                HEALTHY,
                "duplicate",
                "fixture.enabled".into(),
                true.into(),
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    fixture.release("progress-settings");
    assert!(receipt.wait().unwrap().error.is_none());
    fixture.stop(runtime);
}

#[test]
fn large_configuration_is_applied_persisted_and_reloaded_for_both_policies() {
    for persistence in ["beforeApply", "afterApply"] {
        let mut fixture = Fixture::new();
        fixture.manifests.truncate(1);
        let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
        manifest["contributes"]["configuration"]["properties"]["fixture.payload"] = serde_json::json!({
            "type": "array", "title": "Payload", "default": [], "persistence": persistence,
            "maxItems": 5000, "items": { "type": "string", "maxLength": 4096 }
        });
        fixture.manifests[0] = manifest.to_string();
        let payload = serde_json::json!(vec!["x".repeat(4000); 2400]);
        assert!(serde_json::to_vec(&payload).unwrap().len() > 8 * 1024 * 1024);
        let runtime = fixture.start();
        let generation = runtime.begin_query("ready").unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        let outcome = runtime
            .save_configuration(
                HEALTHY,
                "large-settings",
                "fixture.payload".into(),
                payload.clone(),
                std::sync::Arc::new(|_| {})
            )
            .unwrap()
            .wait()
            .unwrap();
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(outcome.saved["fixture.payload"], payload);
        assert_eq!(
            outcome.effective.as_ref().unwrap()["fixture.payload"],
            payload
        );
        fixture.stop(runtime);

        // Startup must initialize the process with the same complete persisted snapshot.
        let runtime = fixture.start();
        assert_eq!(
            runtime.extension_configurations()[0].saved["fixture.payload"],
            payload
        );
        let generation = runtime.begin_query("reloaded").unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        let outcome = runtime
            .save_configuration(
                HEALTHY,
                "small-edit-large-snapshot",
                "fixture.enabled".into(),
                false.into(),
                std::sync::Arc::new(|_| {})
            )
            .unwrap()
            .wait()
            .unwrap();
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(outcome.saved["fixture.payload"], payload);
        assert_eq!(outcome.saved["fixture.enabled"], false);
        fixture.stop(runtime);
    }
}

#[test]
fn live_disable_waits_for_cleanup_without_blocking_other_extensions_and_reenable_has_new_identity()
{
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY) && has_result(&runtime, generation, DELAYED)
    });
    let previous = runtime.instance_id(HEALTHY).unwrap();
    let old_snapshot = runtime.latest_snapshot().unwrap();
    let cleanup = format!("cleanup-{HEALTHY}");
    fixture.block(&cleanup);
    let stopped = runtime.set_extension_enabled(HEALTHY, false).unwrap();
    wait_until(|| fixture.entered(&cleanup));
    assert!(stopped.try_recv().is_err());
    assert!(runtime.set_extension_enabled(HEALTHY, true).is_err());
    assert_eq!(runtime.instance_id(HEALTHY), None);
    let info = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == HEALTHY)
        .unwrap();
    assert!(!info.enabled);
    assert!(info.pending);
    assert_eq!(info.state, nanika_host::RuntimeExtensionState::Stopping);
    let generation = runtime.begin_query("still usable").unwrap();
    wait_until(|| has_result(&runtime, generation, DELAYED));
    assert!(!has_result(&runtime, generation, HEALTHY));
    fixture.release(&cleanup);
    stopped.recv_timeout(WAIT).unwrap().unwrap();
    assert!(
        fixture
            .paths
            .extension_data_root(if cleanup.contains(DELAYED) {
                DELAYED
            } else {
                HEALTHY
            })
            .unwrap()
            .join(format!("{cleanup}.completed"))
            .is_file()
    );
    runtime
        .set_extension_enabled(HEALTHY, true)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert_ne!(runtime.instance_id(HEALTHY).unwrap(), previous);
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    assert!(!std::sync::Arc::ptr_eq(
        &old_snapshot,
        &runtime.latest_snapshot().unwrap()
    ));
    assert!(
        runtime
            .close_view(HEALTHY, previous, generation, "reused-view", 1)
            .is_err()
    );
    runtime.shutdown();
}

#[test]
fn disabling_active_work_preserves_enablement_and_instance_until_work_settles() {
    let fixture = Fixture::new();
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join(format!("background-work-{HEALTHY}")),
        b"active"
    )
    .unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY) && runtime.has_background_work());
    let before = runtime
        .extension_configurations()
        .into_iter()
        .find(|config| config.extension_id == HEALTHY)
        .unwrap();
    assert!(
        runtime
            .save_configuration(
                HEALTHY,
                "reject-active-settings",
                "fixture.enabled".into(),
                false.into(),
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    let after = runtime
        .extension_configurations()
        .into_iter()
        .find(|config| config.extension_id == HEALTHY)
        .unwrap();
    assert_eq!(after.saved, before.saved);
    assert_eq!(after.effective, before.effective);
    let instance = runtime.instance_id(HEALTHY);
    let result = runtime
        .set_extension_enabled(HEALTHY, false)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap();
    let error = result.unwrap_err().error;
    assert_eq!(
        error,
        nanika_host::OperationError::new(nanika_host::OperationErrorCode::OperationPending)
    );
    assert_eq!(runtime.instance_id(HEALTHY), instance);
    assert!(
        runtime
            .extension_info()
            .iter()
            .any(|info| info.id == HEALTHY && info.enabled)
    );
    assert!(runtime.has_background_work());
    runtime.refresh_root_search(generation).unwrap();
    wait_until(|| !runtime.has_background_work());
    runtime
        .set_extension_enabled(HEALTHY, false)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert!(
        !runtime
            .extension_info()
            .iter()
            .find(|info| info.id == HEALTHY)
            .unwrap()
            .enabled
    );
    fixture.stop(runtime);
}

#[test]
fn lifecycle_and_configuration_share_admission_until_after_apply_persistence_finishes() {
    let mut fixture = Fixture::new();
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["configuration"]["properties"]["fixture.enabled"]["persistence"] =
        "afterApply".into();
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    fixture.block("lifecycle-settings");
    let saved = runtime
        .save_configuration(
            HEALTHY,
            "lifecycle-settings",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap();
    wait_until(|| fixture.entered("lifecycle-settings"));
    assert!(runtime.set_extension_enabled(HEALTHY, false).is_err());
    fixture.release("lifecycle-settings");
    assert!(saved.wait().unwrap().error.is_none());
    runtime
        .set_extension_enabled(HEALTHY, false)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert!(
        runtime
            .extension_configurations()
            .iter()
            .find(|config| config.extension_id == HEALTHY)
            .unwrap()
            .effective
            .is_none()
    );
    runtime
        .set_extension_enabled(HEALTHY, true)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let configured: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            nanika_config::ConfigStore::open(
                fixture.paths.config_root(),
                fixture.paths.config_backups_dir()
            )
            .unwrap()
            .extension_configuration_file(HEALTHY)
            .unwrap()
        )
        .unwrap()
    )
    .unwrap();
    assert_eq!(configured["values"]["fixture.enabled"], false);
    runtime.shutdown();
}

#[test]
fn failed_registry_persistence_keeps_live_instance_and_failed_cleanup_remains_visible() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let registry = nanika_config::ConfigStore::open(
        fixture.paths.config_root(),
        fixture.paths.config_backups_dir()
    )
    .unwrap()
    .extensions_file();
    std::fs::create_dir_all(&registry).unwrap();
    assert!(
        runtime
            .set_extension_enabled(HEALTHY, false)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
    assert!(
        runtime
            .extension_info()
            .iter()
            .find(|info| info.id == HEALTHY)
            .unwrap()
            .enabled
    );
    std::fs::remove_dir(&registry).unwrap();
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join(format!("fail-cleanup-{HEALTHY}")),
        b"fail"
    )
    .unwrap();
    assert!(
        runtime
            .set_extension_enabled(HEALTHY, false)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    let info = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == HEALTHY)
        .unwrap();
    assert!(!info.enabled);
    assert_eq!(info.state, nanika_host::RuntimeExtensionState::Failed);
    assert!(info.lifecycle_error.is_some());
    assert!(
        runtime
            .set_extension_enabled(HEALTHY, true)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    runtime.shutdown();
}

#[test]
fn disable_during_initialization_withdraws_and_never_publishes_the_retired_instance() {
    let fixture = Fixture::new();
    let initializing = format!("initialize-{DELAYED}");
    fixture.block(&initializing);
    let runtime = fixture.start();
    wait_until(|| fixture.entered(&initializing));
    let stopped = runtime.set_extension_enabled(DELAYED, false).unwrap();
    wait_until(|| runtime.instance_id(DELAYED).is_none());
    for _ in 0..10 {
        let generation = runtime.begin_query("fixture").unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        assert!(!has_result(&runtime, generation, DELAYED));
    }
    assert!(stopped.try_recv().is_err());
    fixture.release(&initializing);
    stopped.recv_timeout(WAIT).unwrap().unwrap();
    assert!(
        !runtime
            .latest_snapshot()
            .unwrap()
            .results
            .iter()
            .any(|entry| entry.candidate.extension_id() == DELAYED)
    );
    runtime.shutdown();
}

#[test]
fn disable_preserves_active_action_outcome_and_cancels_only_queued_actions() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY) && has_result(&runtime, generation, DELAYED)
    });
    let invoking = format!("invoke-{HEALTHY}-1");
    fixture.block(&invoking);
    let snapshot = runtime.latest_snapshot().unwrap();
    let invoke = || {
        runtime
            .invoke(
                &snapshot,
                HEALTHY,
                "fixture.entry",
                "fixture.run",
                nanika_protocol::ActionInvocation::Default
            )
            .unwrap()
    };
    let active = invoke();
    wait_until(|| fixture.entered(&invoking));
    let queued = invoke();
    let stopped = runtime.set_extension_enabled(HEALTHY, false).unwrap();
    assert!(matches!(
        queued.recv_timeout(WAIT).unwrap().unwrap(),
        nanika_host::ExtensionInvocationOutcome::Cancelled
    ));
    assert!(active.try_recv().is_err());
    assert!(stopped.try_recv().is_err());
    let next = runtime.begin_query("other").unwrap();
    wait_until(|| has_result(&runtime, next, DELAYED));
    fixture.release(&invoking);
    assert!(matches!(
        active.recv_timeout(WAIT).unwrap().unwrap(),
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    stopped.recv_timeout(WAIT).unwrap().unwrap();
    runtime.shutdown();
}

#[test]
fn application_shutdown_interrupts_uncooperative_graceful_stop_and_closes_admission() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let cleanup = format!("cleanup-{HEALTHY}");
    fixture.block(&cleanup);
    let stopped = runtime.set_extension_enabled(HEALTHY, false).unwrap();
    wait_until(|| fixture.entered(&cleanup));
    runtime.request_shutdown();
    assert!(runtime.set_extension_enabled(HEALTHY, true).is_err());
    assert!(stopped.recv_timeout(WAIT).unwrap().is_err());
    runtime.shutdown();
}

#[test]
fn repeated_exit_stops_after_one_restart_and_reports_both_failures() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let runtime = fixture.start();
    wait_until(|| runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready);
    let observed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let phases = std::sync::Arc::clone(&observed);
    let weak = std::sync::Arc::downgrade(&runtime);
    runtime.set_notifier(std::sync::Arc::new(move || {
        if let Some(runtime) = weak.upgrade() {
            for info in runtime
                .extension_info()
                .into_iter()
                .filter(|info| info.pending)
            {
                phases
                    .lock()
                    .unwrap()
                    .push((info.state, info.lifecycle_error));
            }
        }
    }));
    runtime.begin_query("fixture.exit").unwrap();
    let deadline = Instant::now() + WAIT;
    wait_until(|| {
        let info = &runtime.extension_info()[0];
        assert!(
            Instant::now() < deadline,
            "restart did not settle: {info:?}"
        );
        !info.pending
            && info.lifecycle_error.as_ref().is_some_and(|error| {
                matches!(
                    error,
                    nanika_host::LifecycleError::RestartLimitReached { .. }
                )
            })
    });
    assert!(observed.lock().unwrap().iter().any(|(state, error)| *state
        == nanika_host::RuntimeExtensionState::Starting
        && matches!(error, Some(nanika_host::LifecycleError::Restarting { .. }))));
    assert!(observed.lock().unwrap().iter().any(|(state, error)| *state
        == nanika_host::RuntimeExtensionState::Stopping
        && matches!(error, Some(nanika_host::LifecycleError::Stopping { .. }))));
    assert_eq!(
        runtime.extension_info()[0].state,
        nanika_host::RuntimeExtensionState::Failed
    );
    assert!(
        runtime.extension_info()[0].enabled,
        "a crash does not rewrite durable intent"
    );
    assert_eq!(runtime.instance_id(HEALTHY), None);
    assert_eq!(
        std::fs::read_to_string(
            fixture
                .paths
                .extension_data_root(HEALTHY)
                .unwrap()
                .join(format!("initialize-{HEALTHY}.starts"))
        )
        .unwrap()
        .lines()
        .count(),
        2
    );
    runtime.begin_query("normal").unwrap();
    runtime
        .set_extension_enabled(HEALTHY, false)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    runtime
        .set_extension_enabled(HEALTHY, true)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    wait_until(|| runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready);
    fixture.stop(runtime);
}

#[test]
fn crash_restarts_with_new_authority_saved_configuration_and_current_query() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let runtime = fixture.start();
    wait_until(|| runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready);
    let old = runtime.instance_id(HEALTHY).unwrap();
    let initial = runtime.extension_configurations()[0].revision;
    let outcome = runtime
        .save_configuration(
            HEALTHY,
            "saved-before-crash",
            "fixture.enabled".into(),
            serde_json::json!(false),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(outcome.error.is_none());
    assert!(outcome.revision > initial);
    assert_eq!(
        runtime.extension_configurations()[0].revision,
        outcome.revision
    );
    let generation = runtime.begin_query("fixture.exit-once").unwrap();
    wait_until(|| {
        runtime.instance_id(HEALTHY).is_some_and(|id| id != old)
            && runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready
            && has_result(&runtime, generation, HEALTHY)
    });
    assert!(
        runtime
            .with_extension_instance(HEALTHY, old, || ())
            .is_none()
    );
    assert!(runtime.extension_info()[0].lifecycle_error.is_none());
    assert!(runtime.extension_configurations()[0].revision > outcome.revision);
    let starts = std::fs::read_to_string(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join(format!("initialize-{HEALTHY}.starts"))
    )
    .unwrap();
    assert_eq!(starts.lines().count(), 2);
    assert!(starts.lines().last().unwrap().contains("false"));
    fixture.stop(runtime);
}

#[test]
fn initialization_failure_retries_once_without_blocking_other_extensions() {
    let fixture = Fixture::new();
    std::fs::write(
        fixture
            .paths
            .extension_data_root(DELAYED)
            .unwrap()
            .join(format!("fail-initialize-{DELAYED}")),
        b"fail"
    )
    .unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("healthy").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    wait_until(|| {
        runtime.extension_info().iter().any(|info| {
            info.id == DELAYED
                && !info.pending
                && info.lifecycle_error.as_ref().is_some_and(|error| {
                    matches!(
                        error,
                        nanika_host::LifecycleError::RestartLimitReached { .. }
                    )
                })
        })
    });
    let info = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == DELAYED)
        .unwrap();
    let Some(nanika_host::LifecycleError::RestartLimitReached { original, failure }) =
        info.lifecycle_error
    else {
        panic!("expected both initialization failures");
    };
    for cause in [original, failure] {
        assert!(
            cause
                .diagnostic
                .as_deref()
                .is_some_and(|detail| detail.contains("fixture initialization failed"))
        );
    }

    assert_eq!(
        std::fs::read_to_string(
            fixture
                .paths
                .extension_data_root(DELAYED)
                .unwrap()
                .join(format!("initialize-{DELAYED}.starts"))
        )
        .unwrap()
        .lines()
        .count(),
        2
    );
    fixture.stop(runtime);
}

#[test]
fn progress_only_publication_preserves_runtime_action_authority() {
    let fixture = Fixture::new();
    fixture.block(&format!("search-{DELAYED}-1"));
    std::fs::write(
        fixture
            .paths
            .extension_data_root(DELAYED)
            .unwrap()
            .join(format!("empty-search-{DELAYED}")),
        b"empty"
    )
    .unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        has_result(&runtime, generation, HEALTHY) && fixture.entered(&format!("search-{DELAYED}-1"))
    });
    let visible = runtime.latest_snapshot().unwrap();
    assert!(visible.pending_extensions.iter().any(|id| id == DELAYED));
    fixture.release(&format!("search-{DELAYED}-1"));
    wait_until(|| {
        runtime
            .latest_snapshot()
            .is_some_and(|s| s.pending_extensions.is_empty())
    });
    let current = runtime.latest_snapshot().unwrap();
    assert_eq!(visible.authority(), current.authority());
    assert!(!std::sync::Arc::ptr_eq(&visible, &current));
    let result = runtime
        .invoke(
            &visible,
            HEALTHY,
            "fixture.entry",
            "fixture.run",
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert!(matches!(
        result,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    fixture.stop(runtime);
}

#[test]
fn localized_invocation_errors_reach_search_and_settings_without_recording_success() {
    use nanika_protocol::ActionInvocation::{Default as DefaultInvocation, Explicit};
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let package = fixture.paths.data_root().join("resources").join(HEALTHY);
    std::fs::create_dir_all(package.join("locales")).unwrap();
    for (locale, text) in [
        ("en", "Could not complete action"),
        ("zh-Hans", "无法完成操作")
    ] {
        std::fs::write(
            package.join(format!("locales/{locale}.ftl")),
            format!("action-failed = {text}")
        )
        .unwrap();
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
    manifest["contributes"]["configuration"]["actions"] = serde_json::json!([{
        "description": "Fixture action",
        "action": {"id": "fixture.reset", "title": "Reset", "style": "secondary",
            "enabled": true, "allow_default_execution": false}
    }]);
    manifest["contributes"]["configuration"]["quickMenu"] = serde_json::json!([
        {"id": "actions", "title": "Actions", "items": [{"kind":"action", "id":"fixture.reset"}]}
    ]);
    fixture.manifests[0] = manifest.to_string();
    let marker = fixture
        .paths
        .extension_data_root(HEALTHY)
        .unwrap()
        .join("invocation-error-message");
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let mut retained = Vec::new();
    for id in ["action-failed", "missing"] {
        std::fs::write(&marker, id).unwrap();
        let search = runtime
            .invoke_with_usage(
                &runtime.latest_snapshot().unwrap(),
                HEALTHY,
                "fixture.entry",
                "fixture.run",
                "fixture",
                DefaultInvocation
            )
            .unwrap_err();
        let settings = runtime
            .invoke_settings_action(HEALTHY, instance, "fixture.reset", Explicit)
            .unwrap_err();
        let menu = runtime
            .invoke_configuration_menu_action(HEALTHY, instance, "fixture.reset", Explicit)
            .unwrap_err();
        for error in [search, settings, menu] {
            if id == "action-failed" {
                assert!(matches!(
                    &error,
                    nanika_host::OperationError::Extension { .. }
                ));
                retained.push(error);
            } else {
                assert!(matches!(
                    error,
                    nanika_host::OperationError::Host {
                        code: nanika_host::OperationErrorCode::ExtensionProtocol,
                        ..
                    }
                ));
            }
        }
    }
    std::fs::remove_file(marker).unwrap();
    runtime
        .invoke_settings_action(HEALTHY, instance, "fixture.reset", Explicit)
        .unwrap();
    let completion = runtime
        .invoke_with_usage(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.entry",
            "fixture.run",
            "fixture",
            DefaultInvocation
        )
        .unwrap();
    assert!(matches!(
        completion.outcome,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
    runtime.shutdown();
    for error in retained {
        let wire = serde_json::to_value(error).unwrap();
        assert_eq!(wire["error"]["messages"]["en"], "Could not complete action");
        assert_eq!(wire["error"]["messages"]["zh-Hans"], "无法完成操作");
        assert_eq!(wire["error"]["error"]["detail"], "EACCES: fixture action");
    }
    let (storage, stored) =
        nanika_storage::SearchStorageWorker::spawn(fixture.paths.host_database()).unwrap();
    assert_eq!(stored.usage.len(), 1);
    assert_eq!(
        stored.usage[0].execution_count, 1,
        "failed actions must not be recorded as successful"
    );
    storage.shutdown();
    fixture.stop(runtime);
}

#[test]
fn localized_initialization_failures_survive_recovery_and_explicit_reenable() {
    for message in ["initialize-failed", "missing"] {
        let mut fixture = Fixture::new();
        fixture.manifests.truncate(1);
        let package = fixture.paths.data_root().join("resources").join(HEALTHY);
        std::fs::create_dir_all(package.join("locales")).unwrap();
        for (locale, text) in [
            ("en", "Could not initialize extension"),
            ("zh-Hans", "无法初始化扩展")
        ] {
            std::fs::write(
                package.join(format!("locales/{locale}.ftl")),
                format!("initialize-failed = {text}")
            )
            .unwrap();
        }
        let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
        manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
        fixture.manifests[0] = manifest.to_string();
        let marker = fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("initialize-error-message");
        std::fs::write(&marker, message).unwrap();
        let runtime = fixture.start();
        wait_until(|| {
            matches!(
                runtime.extension_info()[0].lifecycle_error,
                Some(nanika_host::LifecycleError::RestartLimitReached { .. })
            )
        });
        let info = runtime.extension_info().remove(0);
        assert!(info.enabled && !info.pending);
        assert_eq!(runtime.instance_id(HEALTHY), None);
        let retained = info.lifecycle_error.unwrap();
        let nanika_host::LifecycleError::RestartLimitReached { original, failure } = &retained
        else {
            unreachable!()
        };
        for cause in [original, failure] {
            let diagnostic = cause.diagnostic.as_ref().unwrap();
            assert!(diagnostic.starts_with("stderr: initialization stderr:"));
            assert!(diagnostic.len() > nanika_protocol::MAX_ERROR_DETAIL_BYTES);
            assert!(diagnostic.len() <= nanika_host::MAX_LIFECYCLE_DIAGNOSTIC_BYTES);
            if message == "initialize-failed" {
                assert!(
                    matches!(&cause.error, nanika_host::OperationError::Extension { error }
                    if error.error.code == "initialize_failed")
                );
            } else {
                assert!(matches!(
                    cause.error,
                    nanika_host::OperationError::Host {
                        code: nanika_host::OperationErrorCode::ExtensionProtocol,
                        ..
                    }
                ));
            }
        }
        let starts = fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join(format!("initialize-{HEALTHY}.starts"));
        assert_eq!(std::fs::read_to_string(&starts).unwrap().lines().count(), 2);
        std::fs::remove_file(marker).unwrap();
        runtime
            .set_extension_enabled(HEALTHY, false)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        runtime
            .set_extension_enabled(HEALTHY, true)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        wait_until(|| {
            runtime.extension_info()[0].state == nanika_host::RuntimeExtensionState::Ready
        });
        assert!(runtime.extension_info()[0].lifecycle_error.is_none());
        assert_eq!(std::fs::read_to_string(starts).unwrap().lines().count(), 3);
        fixture.stop(runtime);
        if message == "initialize-failed" {
            let wire = serde_json::to_value(retained).unwrap();
            for cause in ["original", "failure"] {
                assert_eq!(
                    wire[cause]["error"]["error"]["messages"]["en"],
                    "Could not initialize extension"
                );
                assert_eq!(
                    wire[cause]["error"]["error"]["messages"]["zh-Hans"],
                    "无法初始化扩展"
                );
                assert_eq!(
                    wire[cause]["error"]["error"]["error"]["detail"],
                    "EACCES: fixture initialization"
                );
            }
        }
    }
}

#[test]
fn localized_refresh_failures_retain_warnings_and_results_until_explicit_retry() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let package = fixture.paths.data_root().join("resources").join(HEALTHY);
    std::fs::create_dir_all(package.join("locales")).unwrap();
    for (locale, text) in [
        ("en", "Could not refresh catalog"),
        ("zh-Hans", "无法刷新目录")
    ] {
        std::fs::write(
            package.join(format!("locales/{locale}.ftl")),
            format!("refresh-failed = {text}")
        )
        .unwrap();
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("ready").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let before = runtime.latest_snapshot().unwrap();
    let before_warnings = runtime.search_warnings();
    let marker = fixture
        .paths
        .extension_data_root(HEALTHY)
        .unwrap()
        .join("refresh-error-message");
    let mut retained = None;
    for id in ["refresh-failed", "missing"] {
        std::fs::write(&marker, id).unwrap();
        let errors = runtime.refresh_root_search(generation).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].extension_id.as_deref(), Some(HEALTHY));
        assert!(runtime.search_warnings().contains(&errors[0]));
        assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
        assert!(
            std::sync::Arc::ptr_eq(&before, &runtime.latest_snapshot().unwrap()),
            "refresh failure must preserve the accepted result window"
        );
        if id == "refresh-failed" {
            assert!(matches!(
                errors[0].error,
                nanika_host::OperationError::Extension { .. }
            ));
            retained = Some(errors[0].clone());
        } else {
            assert!(matches!(
                errors[0].error,
                nanika_host::OperationError::Host {
                    code: nanika_host::OperationErrorCode::ExtensionProtocol,
                    ..
                }
            ));
        }
    }
    std::fs::remove_file(marker).unwrap();
    runtime.refresh_root_search(generation).unwrap();
    assert_eq!(runtime.search_warnings(), before_warnings);
    assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
    fixture.stop(runtime);
    let retained = serde_json::to_value(retained.unwrap()).unwrap();
    assert_eq!(retained["extensionId"], HEALTHY);
    assert_eq!(
        retained["error"]["error"]["messages"]["en"],
        "Could not refresh catalog"
    );
    assert_eq!(
        retained["error"]["error"]["messages"]["zh-Hans"],
        "无法刷新目录"
    );
    assert_eq!(
        retained["error"]["error"]["error"]["detail"],
        "fixture scan could not read its source"
    );
}

#[test]
fn localized_configuration_failures_preserve_transaction_facts_and_explicit_retry() {
    for policy in ["beforeApply", "afterApply"] {
        let mut fixture = Fixture::new();
        fixture.manifests.truncate(1);
        let package = fixture.paths.data_root().join("resources").join(HEALTHY);
        std::fs::create_dir_all(package.join("locales")).unwrap();
        for (locale, text) in [
            ("en", "Could not apply settings"),
            ("zh-Hans", "无法应用设置")
        ] {
            std::fs::write(
                package.join(format!("locales/{locale}.ftl")),
                format!("apply-failed = {text}")
            )
            .unwrap();
        }
        let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
        manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
        manifest["contributes"]["configuration"]["properties"]["fixture.enabled"]["persistence"] =
            policy.into();
        fixture.manifests[0] = manifest.to_string();
        let runtime = fixture.start();
        let generation = runtime.begin_query("ready").unwrap();
        wait_until(|| has_result(&runtime, generation, HEALTHY));
        let instance = runtime.instance_id(HEALTHY).unwrap();
        let marker = fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("configuration-error-message");
        let mut retained = None;
        for id in ["apply-failed", "missing"] {
            std::fs::write(&marker, id).unwrap();
            let request = format!("localized-configuration-{id}");
            fixture.block(&request);
            let receipt = runtime
                .save_configuration(
                    HEALTHY,
                    &request,
                    "fixture.enabled".into(),
                    false.into(),
                    std::sync::Arc::new(|_| {})
                )
                .unwrap();
            wait_until(|| fixture.entered(&request));
            // The accepted operation owns the reservation until its actual result arrives.
            assert!(
                runtime
                    .save_configuration(
                        HEALTHY,
                        "duplicate",
                        "fixture.enabled".into(),
                        true.into(),
                        std::sync::Arc::new(|_| {})
                    )
                    .is_err()
            );
            fixture.release(&request);
            let outcome = receipt.wait().unwrap();
            assert_eq!(outcome.saved["fixture.enabled"], policy == "afterApply");
            assert!(outcome.effective.is_none());
            let cause = match (policy, outcome.error.unwrap()) {
                (
                    "beforeApply",
                    nanika_host::ConfigurationSaveError::SavedButNotApplied { cause }
                ) => cause,
                (
                    "afterApply",
                    nanika_host::ConfigurationSaveError::UnconfirmedNotSaved { cause }
                ) => cause,
                _ => panic!("failure must preserve the persistence policy")
            };
            if id == "apply-failed" {
                assert!(matches!(
                    &*cause,
                    nanika_host::OperationError::Extension { .. }
                ));
                retained = Some(cause);
            } else {
                assert!(matches!(
                    *cause,
                    nanika_host::OperationError::Host {
                        code: nanika_host::OperationErrorCode::ExtensionProtocol,
                        ..
                    }
                ));
            }
            assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
        }
        std::fs::remove_file(marker).unwrap();
        let outcome = runtime
            .save_configuration(
                HEALTHY,
                "explicit-retry",
                "fixture.enabled".into(),
                false.into(),
                std::sync::Arc::new(|_| {})
            )
            .unwrap()
            .wait()
            .unwrap();
        assert!(outcome.error.is_none());
        assert_eq!(outcome.saved["fixture.enabled"], false);
        assert_eq!(outcome.effective.unwrap()["fixture.enabled"], false);
        assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
        fixture.stop(runtime);
        let retained = serde_json::to_value(retained.unwrap()).unwrap();
        assert_eq!(
            retained["error"]["messages"]["en"],
            "Could not apply settings"
        );
        assert_eq!(retained["error"]["messages"]["zh-Hans"], "无法应用设置");
        assert_eq!(
            retained["error"]["error"]["detail"],
            "EACCES: fixture configuration"
        );
    }
}

#[test]
fn localized_view_failures_preserve_the_open_view_until_close_succeeds() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let package = fixture.paths.data_root().join("resources").join(HEALTHY);
    std::fs::create_dir_all(package.join("locales")).unwrap();
    for (locale, text) in [("en", "Could not update view"), ("zh-Hans", "无法更新视图")] {
        std::fs::write(
            package.join(format!("locales/{locale}.ftl")),
            format!("view-failed = {text}")
        )
        .unwrap();
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
    manifest["contributes"]["views"] = serde_json::json!([{"id":"fixture.view", "title":"Fixture view", "description":"View errors"}]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation
                && snapshot
                    .results
                    .iter()
                    .any(|result| result.candidate.entry_id() == "fixture.view")
        })
    });
    let opened = runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect:
            nanika_protocol::NavigationEffect::Push {
                view_id, revision, ..
            },
        ..
    } = opened
    else {
        panic!("view opens")
    };
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let mut retained = Vec::new();
    for (marker, close) in [
        ("view-error-message", false),
        ("view-close-error-message", true)
    ] {
        let marker = fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join(marker);
        for id in ["view-failed", "missing"] {
            std::fs::write(&marker, id).unwrap();
            let receiver = if close {
                runtime.close_view(HEALTHY, instance, generation, &view_id, revision)
            } else {
                runtime.view_event(
                    HEALTHY,
                    instance,
                    generation,
                    &view_id,
                    revision,
                    nanika_protocol::ViewEvent::Invalidated
                )
            }
            .unwrap();
            let error = receiver.recv_timeout(WAIT).unwrap().unwrap_err();
            if id == "view-failed" {
                assert!(matches!(
                    &error,
                    nanika_host::OperationError::Extension { .. }
                ));
                retained.push(error);
            } else {
                assert!(matches!(
                    error,
                    nanika_host::OperationError::Host {
                        code: nanika_host::OperationErrorCode::ExtensionProtocol,
                        ..
                    }
                ));
            }
            let chunk = runtime
                .read_text(
                    HEALTHY,
                    instance,
                    generation,
                    view_id.clone(),
                    nanika_protocol::TextRead {
                        document_id: "test.text".into(),
                        revision: "fixture".into(),
                        index: 0
                    }
                )
                .unwrap()
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap();
            assert_eq!(
                _text_chunk(chunk).value,
                "Fixture view",
                "failed update/close must retain the open source"
            );
        }
        std::fs::remove_file(marker).unwrap();
    }
    runtime
        .view_event(
            HEALTHY,
            instance,
            generation,
            &view_id,
            revision,
            nanika_protocol::ViewEvent::Resumed
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let closed = runtime
        .close_view(HEALTHY, instance, generation, &view_id, revision)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert_eq!(closed.effect, nanika_protocol::NavigationEffect::Pop);
    assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
    runtime.shutdown();
    for error in retained {
        let wire = serde_json::to_value(error).unwrap();
        assert_eq!(wire["error"]["messages"]["en"], "Could not update view");
        assert_eq!(wire["error"]["messages"]["zh-Hans"], "无法更新视图");
        assert_eq!(wire["error"]["error"]["detail"], "EACCES: fixture view");
    }
    fixture.stop(runtime);
}

#[test]
fn localized_text_failures_survive_runtime_delivery_and_allow_explicit_retry() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let package = fixture.paths.data_root().join("resources").join(HEALTHY);
    std::fs::create_dir_all(package.join("locales")).unwrap();
    for (locale, text) in [
        ("en", "Could not read document"),
        ("zh-Hans", "无法读取文档")
    ] {
        std::fs::write(
            package.join(format!("locales/{locale}.ftl")),
            format!("read-failed = {text}")
        )
        .unwrap();
    }
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["localization"] = serde_json::json!({"defaultLocale":"en", "resources":{"en":["locales/en.ftl"], "zh-Hans":["locales/zh-Hans.ftl"]}});
    manifest["contributes"]["views"] = serde_json::json!([{"id":"fixture.view", "title":"Fixture view", "description":"Text read errors"}]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation
                && snapshot
                    .results
                    .iter()
                    .any(|result| result.candidate.entry_id() == "fixture.view")
        })
    });
    let opened = runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect: nanika_protocol::NavigationEffect::Push { view_id, .. },
        ..
    } = opened
    else {
        panic!("view opens");
    };
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let marker = fixture
        .paths
        .extension_data_root(HEALTHY)
        .unwrap()
        .join("text-error-message");
    for id in ["read-failed", "missing"] {
        std::fs::write(&marker, id).unwrap();
        let error = runtime
            .read_text(
                HEALTHY,
                instance,
                generation,
                view_id.clone(),
                nanika_protocol::TextRead {
                    document_id: "test.text".into(),
                    revision: "fixture".into(),
                    index: 0
                }
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap_err();
        let wire = serde_json::to_value(error).unwrap();
        if id == "read-failed" {
            assert_eq!(wire["kind"], "extension");
            assert_eq!(wire["error"]["messages"]["en"], "Could not read document");
            assert_eq!(wire["error"]["messages"]["zh-Hans"], "无法读取文档");
            assert_eq!(wire["error"]["error"]["detail"], "EACCES: fixture document");
        } else {
            assert_eq!(wire["kind"], "host");
            assert_eq!(wire["code"], "extensionProtocol");
        }
    }
    std::fs::remove_file(marker).unwrap();
    let chunk = runtime
        .read_text(
            HEALTHY,
            instance,
            generation,
            view_id.clone(),
            nanika_protocol::TextRead {
                document_id: "test.text".into(),
                revision: "fixture".into(),
                index: 0
            }
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert_eq!(_text_chunk(chunk).value, "Fixture view");
    assert_eq!(runtime.instance_id(HEALTHY), Some(instance));
    fixture.stop(runtime);
}

#[test]
fn pending_text_read_does_not_serialize_external_view_input() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["views"] = serde_json::json!([{
        "id": "fixture.view", "title": "Fixture view", "description": "Text read concurrency"
    }]);
    fixture.manifests[0] = manifest.to_string();
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("defer-text-read"),
        b"defer"
    )
    .unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|snapshot| {
            snapshot.generation == generation
                && snapshot
                    .results
                    .iter()
                    .any(|result| result.candidate.entry_id() == "fixture.view")
        })
    });
    let opened = runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect:
            nanika_protocol::NavigationEffect::Push {
                view_id, revision, ..
            },
        ..
    } = opened
    else {
        panic!("view opens")
    };
    let instance = runtime
        .extension_info()
        .into_iter()
        .find(|info| info.id == HEALTHY)
        .unwrap()
        .instance_id
        .unwrap();
    let read = nanika_protocol::TextRead {
        document_id: "test.text".into(),
        revision: "fixture".into(),
        index: 0
    };
    assert!(
        runtime
            .read_text(
                HEALTHY,
                instance + 100,
                generation,
                view_id.clone(),
                read.clone()
            )
            .is_err()
    );
    let pending = runtime
        .read_text(HEALTHY, instance, generation, view_id.clone(), read)
        .unwrap();
    wait_until(|| fixture.entered("text-read"));
    assert!(pending.try_recv().is_err());
    let input = runtime
        .view_event(
            HEALTHY,
            instance,
            generation,
            view_id,
            revision,
            nanika_protocol::ViewEvent::Resumed
        )
        .unwrap();
    assert!(
        input.recv_timeout(WAIT).unwrap().is_ok(),
        "view input completes before deferred text is released"
    );
    assert_eq!(
        _text_chunk(pending.recv_timeout(WAIT).unwrap().unwrap()).value,
        "Fixture view"
    );
    fixture.stop(runtime);
}

#[test]
fn settings_actions_validate_declaration_confirmation_and_instance_and_share_admission() {
    use nanika_protocol::ActionInvocation::{Confirmed, Default as DefaultInvocation, Explicit};
    let mut fixture = Fixture::new();
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["configuration"]["actions"] = serde_json::json!([{
        "description": "Delete fixture data.",
        "action": {"id": "fixture.reset", "title": "Reset", "style": "destructive",
            "enabled": true, "allow_default_execution": false, "confirmation_title": "Reset now?"}
    }]);
    manifest["contributes"]["configuration"]["quickMenu"] = serde_json::json!([
        {"id": "display", "title": "Display", "items": [{"kind": "toggle", "key": "fixture.enabled"}]},
        {"id": "danger", "title": "Danger zone", "items": [{"kind": "action", "id": "fixture.reset"}]}
    ]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let menu = runtime.configuration_menu(HEALTHY, instance).unwrap();
    assert_eq!(menu.groups.len(), 2);
    assert!(runtime.configuration_menu(HEALTHY, instance + 1).is_err());
    assert!(
        runtime
            .save_menu_configuration(
                HEALTHY,
                instance + 1,
                menu.revision,
                "fixture.enabled".into(),
                false,
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    let outcome = runtime
        .save_menu_configuration(
            HEALTHY,
            instance,
            menu.revision,
            "fixture.enabled".into(),
            false,
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(outcome.error.is_none());
    assert_eq!(outcome.saved["fixture.enabled"], false);
    assert!(matches!(
        runtime
            .configuration_menu(HEALTHY, instance)
            .unwrap()
            .groups[0]
            .items[0],
        nanika_host::ConfigurationMenuControl::Toggle { checked: false, .. }
    ));
    assert!(
        runtime
            .save_menu_configuration(
                HEALTHY,
                instance,
                menu.revision,
                "fixture.enabled".into(),
                true,
                std::sync::Arc::new(|_| {})
            )
            .is_err()
    );
    for (id, owner, invocation) in [
        ("fixture.reset", instance, Explicit),
        ("fixture.reset", instance, DefaultInvocation),
        ("undeclared", instance, Confirmed),
        ("fixture.reset", instance + 1, Confirmed)
    ] {
        assert!(
            runtime
                .invoke_configuration_menu_action(HEALTHY, owner, id, invocation)
                .is_err()
        );
    }
    let invoking = format!("invoke-{HEALTHY}-1");
    fixture.block(&invoking);
    let worker = std::sync::Arc::clone(&runtime);
    let task = std::thread::spawn(move || {
        worker.invoke_configuration_menu_action(HEALTHY, instance, "fixture.reset", Confirmed)
    });
    wait_until(|| fixture.entered(&invoking));
    assert!(
        runtime
            .invoke_settings_action(HEALTHY, instance, "fixture.reset", Confirmed)
            .is_err()
    );
    assert!(runtime.set_extension_enabled(HEALTHY, false).is_err());
    fixture.release(&invoking);
    task.join().unwrap().unwrap();
    runtime
        .invoke_settings_action(HEALTHY, instance, "fixture.reset", Confirmed)
        .unwrap();
    fixture.stop(runtime);
}

#[test]
fn state_after_view_close_is_independent_of_interleaved_settings_write() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["permissions"] = serde_json::json!(["state.read", "state.write"]);
    manifest["state"] = serde_json::json!({"schemaVersion": 1, "maxBytes": 512, "schema": {
        "type": "object", "properties": {"id": {"type": "string", "maxLength": 128}}
    }});
    manifest["contributes"]["views"] = serde_json::json!([{"id": "fixture.view", "title": "Fixture view", "description": "State after close"}]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let opened = runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect:
            nanika_protocol::NavigationEffect::Push {
                view_id, revision, ..
            },
        ..
    } = opened
    else {
        panic!("expected open view");
    };
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("state-after-view-close"),
        b"enabled"
    )
    .unwrap();
    let instance = runtime.instance_id(HEALTHY).unwrap();
    runtime
        .close_view(HEALTHY, instance, generation, view_id, revision)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let settings = runtime
        .save_configuration(
            HEALTHY,
            "state-interleave",
            "fixture.enabled".into(),
            false.into(),
            std::sync::Arc::new(|_| {})
        )
        .unwrap()
        .wait()
        .unwrap();
    wait_until(|| {
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("state-verified")
            .exists()
    });
    assert!(settings.error.is_none());
    assert_eq!(settings.saved["fixture.enabled"], false);
    assert_eq!(settings.effective.unwrap()["fixture.enabled"], false);
    let state = nanika_storage::ExtensionStateStore::open(
        &fixture.paths.extension_state_database(HEALTHY).unwrap(),
        HEALTHY,
        512
    )
    .unwrap()
    .read()
    .unwrap();
    assert_eq!(state.revision, 1);
    assert_eq!(state.value, serde_json::json!({}));
    let other = nanika_storage::ExtensionStateStore::open(
        &fixture
            .paths
            .extension_state_database("com.example.foreign")
            .unwrap(),
        "com.example.foreign",
        512
    )
    .unwrap()
    .read()
    .unwrap();
    assert_eq!(other.revision, 0);
    fixture.stop(runtime);
}

#[test]
fn conversation_fixture_roundtrips_inputs_text_permissions_and_closed_view_failures() {
    use nanika_protocol::{ConversationEvent, ConversationOperationState, View, ViewEvent};
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["views"] = serde_json::json!([{"id":"fixture.view", "title":"Conversation fixture", "description":"Conversation contract"}]);
    fixture.manifests[0] = manifest.to_string();
    std::fs::write(
        fixture
            .paths
            .extension_data_root(HEALTHY)
            .unwrap()
            .join("conversation-fixture"),
        b"enabled"
    )
    .unwrap();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|snapshot| {
            snapshot
                .results
                .iter()
                .any(|result| result.candidate.entry_id() == "fixture.view")
        })
    });
    let opened = runtime
        .invoke(
            &runtime.latest_snapshot().unwrap(),
            HEALTHY,
            "fixture.view",
            nanika_protocol::VIEW_OPEN_ACTION_ID,
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    let nanika_host::ExtensionInvocationOutcome::Completed {
        effect:
            nanika_protocol::NavigationEffect::Push {
                view_id,
                mut revision,
                view
            }
    } = opened
    else {
        panic!("expected conversation view");
    };
    let View::Conversation { conversation } = *view else {
        panic!("expected conversation");
    };
    let binding = conversation.binding.clone();
    let instance = runtime.instance_id(HEALTHY).unwrap();
    let event = |event, revision: &mut u64| {
        let completion = runtime
            .view_event(
                HEALTHY,
                instance,
                generation,
                &view_id,
                *revision,
                ViewEvent::Conversation { event }
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        *revision = completion.revision;
        let Some(View::Conversation { conversation }) = completion.view else {
            panic!("expected updated conversation");
        };
        conversation
    };
    let submit = |control: &str, sequence: u32, text: &str| ConversationEvent::TextSubmitted {
        binding: binding.clone(),
        control_id: control.into(),
        submission_id: sequence.try_into().unwrap(),
        text: text.into()
    };
    let index = |source: &nanika_protocol::TranscriptSource, offset| {
        let response = runtime
            .read_text(
                HEALTHY,
                instance,
                generation,
                view_id.clone(),
                nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Index {
                    source: source.clone(),
                    offset,
                    since: 0
                })
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .unwrap();
        let nanika_protocol::SourceChunk::Transcript { entries, .. } = response else {
            panic!("expected transcript index")
        };
        entries
    };
    let initial = index(&conversation.transcript, 0);
    let old_document = &initial[0].message.document;
    let old_read = nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Text {
        source: conversation.transcript.clone(),
        read: nanika_protocol::TextRead {
            document_id: old_document.id.clone(),
            revision: old_document.revision.clone(),
            index: 0
        }
    });
    assert_eq!(
        _text_chunk(
            runtime
                .read_text(
                    HEALTHY,
                    instance,
                    generation,
                    view_id.clone(),
                    old_read.clone()
                )
                .unwrap()
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap()
        )
        .value,
        "Hello"
    );
    let updated = event(submit("composer", 1, "Streaming input 世界"), &mut revision);
    assert!(matches!(
        updated.operation.as_ref().unwrap().state,
        ConversationOperationState::Admitted {}
    ));
    let updated_index = index(&updated.transcript, 0);
    assert_ne!(
        updated_index[0].message.document.revision,
        old_document.revision
    );
    assert!(
        runtime
            .read_text(HEALTHY, instance, generation, view_id.clone(), old_read)
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    let document = &updated_index[0].message.document;
    let read = nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Text {
        source: updated.transcript.clone(),
        read: nanika_protocol::TextRead {
            document_id: document.id.clone(),
            revision: document.revision.clone(),
            index: 0
        }
    });
    assert_eq!(
        _text_chunk(
            runtime
                .read_text(HEALTHY, instance, generation, view_id.clone(), read)
                .unwrap()
                .recv_timeout(WAIT)
                .unwrap()
                .unwrap()
        )
        .value,
        "Streaming input 世界"
    );
    let renamed = event(submit("rename", 2, "Native title"), &mut revision);
    assert_eq!(renamed.title, "Native title".into());
    let permission = ConversationEvent::PermissionSelected {
        binding: binding.clone(),
        request_id: "permission-1".into(),
        option_id: "allow-once".into()
    };
    assert!(
        event(permission.clone(), &mut revision)
            .permissions
            .is_empty()
    );
    assert!(
        runtime
            .view_event(
                HEALTHY,
                instance,
                generation,
                &view_id,
                revision,
                ViewEvent::Conversation { event: permission }
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    let stopped = event(
        ConversationEvent::ActionInvoked {
            binding: binding.clone(),
            submission_id: 3.try_into().unwrap(),
            action_id: "stop".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        },
        &mut revision
    );
    assert!(matches!(
        stopped.operation.as_ref().unwrap().state,
        ConversationOperationState::Completed {}
    ));
    let page = index(&stopped.transcript, 1);
    assert_eq!(page.len(), 2);
    assert_eq!(page[0].ordinal, 1);
    let switched = event(
        ConversationEvent::ActionInvoked {
            binding: binding.clone(),
            submission_id: 4.try_into().unwrap(),
            action_id: "switch".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        },
        &mut revision
    );
    assert_ne!(switched.binding, binding);
    assert!(
        runtime
            .view_event(
                HEALTHY,
                instance,
                generation,
                &view_id,
                revision,
                ViewEvent::Conversation {
                    event: submit("composer", 5, "stale")
                }
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    runtime
        .close_view(HEALTHY, instance, generation, &view_id, revision)
        .unwrap()
        .recv_timeout(WAIT)
        .unwrap()
        .unwrap();
    assert!(
        runtime
            .view_event(
                HEALTHY,
                instance,
                generation,
                &view_id,
                revision,
                ViewEvent::Resumed
            )
            .unwrap()
            .recv_timeout(WAIT)
            .unwrap()
            .is_err()
    );
    fixture.stop(runtime);
}

#[test]
fn extensions_receive_independent_data_cache_and_temporary_roots() {
    let fixture = Fixture::new();
    let runtime = fixture.start();
    for id in [HEALTHY, DELAYED] {
        let data = fixture.paths.extension_data_root(id).unwrap();
        let cache = fixture.paths.extension_cache_root(id).unwrap();
        wait_until(|| data.join("runtime-paths.txt").exists());
        let observed = std::fs::read_to_string(data.join("runtime-paths.txt")).unwrap();
        assert_eq!(
            observed,
            format!(
                "{}\n{}\n{}\n",
                data.display(),
                cache.display(),
                cache.join("tmp").display()
            )
        );
        assert!(cache.join("tmp").is_dir());
    }
    assert!(!fixture.paths.data_root().join("runtime-paths.txt").exists());
    fixture.stop(runtime);
}

#[test]
fn platform_filtered_settings_and_menu_actions_cannot_be_invoked() {
    let mut fixture = Fixture::new();
    let other_platform = if cfg!(target_os = "macos") {
        "windows"
    } else {
        "macos"
    };
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["contributes"]["configuration"]["properties"] = serde_json::json!({
        "otherPlatform": {
            "title": "Other platform only",
            "type": "string",
            "default": "",
            "persistence": "afterApply",
            "platforms": [other_platform]
        }
    });
    manifest["contributes"]["configuration"]["actions"] = serde_json::json!([{
        "description": "Platform gated action",
        "property": "otherPlatform",
        "action": {
            "id": "fixture.platform_gated",
            "title": "Test",
            "icon": "play",
            "style": "secondary",
            "enabled": true,
            "allow_default_execution": false
        }
    }]);
    manifest["contributes"]["configuration"]["quickMenu"] = serde_json::json!([{
        "id": "actions",
        "title": "Actions",
        "items": [{"kind": "action", "id": "fixture.platform_gated"}]
    }]);
    fixture.manifests[0] = manifest.to_string();
    let runtime = fixture.start();
    let generation = runtime.begin_query("fixture").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let instance = runtime.instance_id(HEALTHY).unwrap();
    for error in [
        runtime
            .invoke_settings_action(
                HEALTHY,
                instance,
                "fixture.platform_gated",
                nanika_protocol::ActionInvocation::Explicit
            )
            .unwrap_err(),
        runtime
            .invoke_configuration_menu_action(
                HEALTHY,
                instance,
                "fixture.platform_gated",
                nanika_protocol::ActionInvocation::Explicit
            )
            .unwrap_err()
    ] {
        assert!(matches!(
            error,
            nanika_host::OperationError::Host {
                code: nanika_host::OperationErrorCode::ActionUnavailable,
                ..
            }
        ));
    }
    fixture.stop(runtime);
}

#[test]
fn command_preferences_gate_visibility_and_confirmation_without_spawning_on_demand_workers() {
    let mut fixture = Fixture::new();
    fixture.manifests.truncate(1);
    let mut manifest: serde_json::Value = serde_json::from_str(&fixture.manifests[0]).unwrap();
    manifest["activation"] = "onDemand".into();
    manifest["contributes"]
        .as_object_mut()
        .unwrap()
        .remove("rootSearch");
    manifest["contributes"]["commands"] = serde_json::json!([
        {
            "command": "fixture.plain",
            "action": {
                "id": nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "title": "Plain command",
                "style": "primary",
                "enabled": true,
                "allow_default_execution": true
            },
            "title": "Plain command",
            "description": "Runs without confirmation"
        },
        {
            "command": "fixture.entry",
            "action": {
                "id": nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "title": "Empty Trash",
                "style": "destructive",
                "enabled": true,
                "allow_default_execution": false,
                "confirmation_title": "Empty Trash?",
                "confirmation_description": "Permanent action."
            },
            "title": "Empty Trash",
            "description": "Deletes trash items"
        },
        {
            "command": "fixture.shutdown",
            "action": {
                "id": nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "title": "Shut Down",
                "style": "destructive",
                "enabled": true,
                "allow_default_execution": false,
                "confirmation_title": "Shut Down?",
                "confirmation_description": "Turns off the computer."
            },
            "title": "Shut Down",
            "description": "Powers off"
        }
    ]);
    fixture.manifests[0] = manifest.to_string();
    let initializing = format!("initialize-{HEALTHY}");
    let runtime = fixture.start();

    let commands = runtime.extension_commands();
    let initial = &commands[HEALTHY];
    assert_eq!(initial.len(), 3);
    let trash = initial
        .iter()
        .find(|cmd| cmd.command == "fixture.entry")
        .unwrap();
    assert!(trash.confirmable && trash.enabled && trash.require_confirmation);
    let plain = initial
        .iter()
        .find(|cmd| cmd.command == "fixture.plain")
        .unwrap();
    assert!(!plain.confirmable && plain.enabled && !plain.require_confirmation);

    // Confirmable commands expose confirmation_skippable from the host.
    let generation = runtime.begin_query("Empty Trash").unwrap();
    wait_until(|| has_result(&runtime, generation, HEALTHY));
    let snapshot = runtime.latest_snapshot().unwrap();
    let trash_action = &snapshot
        .results
        .iter()
        .find(|item| item.candidate.entry_id() == "fixture.entry")
        .unwrap()
        .candidate
        .actions()[0];
    assert!(trash_action.confirmation_skippable);
    assert!(trash_action.confirmation_title.is_some());
    assert!(!trash_action.allow_default_execution);

    // Hiding a command removes it from Root Search and rejects invocation without spawning.
    let hidden = runtime
        .save_command_preference(HEALTHY, "fixture.entry", Some(false), None)
        .unwrap();
    assert!(!hidden.enabled);
    let hide_generation = runtime.begin_query("Empty Trash").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= hide_generation
                && !s
                    .results
                    .iter()
                    .any(|r| r.candidate.entry_id() == "fixture.entry")
        })
    });
    assert!(
        runtime
            .invoke_with_usage(
                &snapshot,
                HEALTHY,
                "fixture.entry",
                nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                "Empty Trash",
                nanika_protocol::ActionInvocation::Confirmed
            )
            .is_err()
    );
    assert!(!fixture.entered(&initializing));
    assert_eq!(
        runtime.extension_info()[0].state,
        nanika_host::RuntimeExtensionState::Dormant
    );

    // Re-enabling restores the command while keeping the extension dormant.
    let restored = runtime
        .save_command_preference(HEALTHY, "fixture.entry", Some(true), None)
        .unwrap();
    assert!(restored.enabled);
    let restore_generation = runtime.begin_query("Empty Trash").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= restore_generation
                && s.results
                    .iter()
                    .any(|r| r.candidate.entry_id() == "fixture.entry")
        })
    });
    assert!(!fixture.entered(&initializing));

    // Reject disabling confirmation on non-confirmable commands or Default invocations.
    let plain_generation = runtime.begin_query("Plain command").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= plain_generation
                && s.results
                    .iter()
                    .any(|r| r.candidate.entry_id() == "fixture.plain")
        })
    });
    let plain_snapshot = runtime.latest_snapshot().unwrap();
    assert!(
        runtime
            .invoke_with_usage_and_options(
                &plain_snapshot,
                nanika_host::RuntimeInvocation {
                    extension_id: HEALTHY,
                    entry_id: "fixture.plain",
                    action_id: nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    query_context: "Plain command",
                    invocation: nanika_protocol::ActionInvocation::Confirmed,
                    disable_confirmation: true
                }
            )
            .is_err()
    );
    let trash_generation = runtime.begin_query("Empty Trash").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= trash_generation
                && s.results
                    .iter()
                    .any(|r| r.candidate.entry_id() == "fixture.entry")
        })
    });
    let trash_snapshot = runtime.latest_snapshot().unwrap();
    assert!(
        runtime
            .invoke_with_usage_and_options(
                &trash_snapshot,
                nanika_host::RuntimeInvocation {
                    extension_id: HEALTHY,
                    entry_id: "fixture.entry",
                    action_id: nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    query_context: "Empty Trash",
                    invocation: nanika_protocol::ActionInvocation::Default,
                    disable_confirmation: true
                }
            )
            .is_err()
    );

    // Turning off confirmation via the dialog persists the preference and updates only that command.
    let completion = runtime
        .invoke_with_usage_and_options(
            &trash_snapshot,
            nanika_host::RuntimeInvocation {
                extension_id: HEALTHY,
                entry_id: "fixture.entry",
                action_id: nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                query_context: "Empty Trash",
                invocation: nanika_protocol::ActionInvocation::Confirmed,
                disable_confirmation: true
            }
        )
        .unwrap();
    assert!(matches!(
        completion.outcome,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));
    let after = runtime.extension_commands();
    let updated_trash = after[HEALTHY]
        .iter()
        .find(|cmd| cmd.command == "fixture.entry")
        .unwrap();
    let sibling_shutdown = after[HEALTHY]
        .iter()
        .find(|cmd| cmd.command == "fixture.shutdown")
        .unwrap();
    assert!(!updated_trash.require_confirmation);
    assert!(sibling_shutdown.require_confirmation);

    // Updated trash candidate runs directly with ActionInvocation::Default; shutdown still requires confirmation.
    let verify_generation = runtime.begin_query("Empty Trash").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= verify_generation
                && s.results.iter().any(|r| {
                    r.candidate.entry_id() == "fixture.entry"
                        && r.candidate.actions()[0].allow_default_execution
                })
        })
    });
    let verify_snapshot = runtime.latest_snapshot().unwrap();
    let trash_action_after = &verify_snapshot
        .results
        .iter()
        .find(|r| r.candidate.entry_id() == "fixture.entry")
        .unwrap()
        .candidate
        .actions()[0];
    assert!(trash_action_after.confirmation_title.is_none());
    assert!(trash_action_after.allow_default_execution);
    let direct_completion = runtime
        .invoke_with_usage(
            &verify_snapshot,
            HEALTHY,
            "fixture.entry",
            nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
            "Empty Trash",
            nanika_protocol::ActionInvocation::Default
        )
        .unwrap();
    assert!(matches!(
        direct_completion.outcome,
        nanika_host::ExtensionInvocationOutcome::Completed { .. }
    ));

    let shutdown_generation = runtime.begin_query("Shut Down").unwrap();
    wait_until(|| {
        runtime.latest_snapshot().is_some_and(|s| {
            s.generation >= shutdown_generation
                && s.results
                    .iter()
                    .any(|r| r.candidate.entry_id() == "fixture.shutdown")
        })
    });
    let shutdown_snapshot = runtime.latest_snapshot().unwrap();
    let shutdown_action = &shutdown_snapshot
        .results
        .iter()
        .find(|r| r.candidate.entry_id() == "fixture.shutdown")
        .unwrap()
        .candidate
        .actions()[0];
    assert!(shutdown_action.confirmation_title.is_some());
    assert!(shutdown_action.confirmation_skippable);
    assert!(!shutdown_action.allow_default_execution);

    fixture.stop(runtime);
}

fn _text_chunk(source: nanika_protocol::SourceChunk) -> nanika_protocol::TextChunk {
    let nanika_protocol::SourceChunk::Text { chunk } = source else {
        panic!("expected text source")
    };
    chunk
}
