use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::search_delivery::run_delivery;
use crate::{DesktopRuntime, SearchDelivery, SearchSession};

#[test]
fn one_unacknowledged_message_coalesces_updates_and_surfaces_startup_failure() {
    let (output, received) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |body| {
        let tauri::ipc::InvokeResponseBody::Json(json) = body else {
            panic!("expected JSON")
        };
        output.send(json).unwrap();
        Ok(())
    });
    let shared = Arc::new(Mutex::new(DesktopRuntime {
        session: Some(SearchSession::new(
            1,
            channel,
            tauri::ipc::Channel::new(|_| Ok(()))
        )),
        ..Default::default()
    }));
    let (wakes, receiver) = mpsc::sync_channel(1);
    let worker = Arc::clone(&shared);
    let thread = std::thread::spawn(move || {
        run_delivery(
            &worker,
            receiver,
            &Mutex::new(crate::SettingsApplications::default())
        )
    });
    wakes.send(SearchDelivery::Wake).unwrap();
    let first = received.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(first.contains("\"phase\":\"searching\""));
    assert!(first.contains("\"sessionId\":1"));
    {
        let mut state = shared.lock().unwrap();
        state.fail_startup(nanika_host::OperationError::with_detail(
            nanika_host::OperationErrorCode::HostStorageUnavailable,
            "internal startup failure"
        ));
    }
    wakes.send(SearchDelivery::Wake).unwrap();
    assert!(received.recv_timeout(Duration::from_millis(50)).is_err());
    shared.lock().unwrap().session.as_mut().unwrap().in_flight = None;
    wakes.send(SearchDelivery::Wake).unwrap();
    let next = received.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(next.contains("\"phase\":\"error\""));
    assert!(next.contains("\"revision\":2"));
    assert!(!next.contains("internal startup failure"));
    assert!(next.contains("\"code\":\"hostStorageUnavailable\""));
    assert!(!next.contains("\"results\""));
    assert!(!next.contains("\"current\""));
    wakes.send(SearchDelivery::Shutdown).unwrap();
    thread.join().unwrap();
}

#[test]
fn channel_callback_can_acknowledge_without_the_shared_state_lock() {
    let shared = Arc::new(Mutex::new(DesktopRuntime::default()));
    let callback_state = Arc::clone(&shared);
    let (sent, received) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |_| {
        let mut state = callback_state
            .try_lock()
            .expect("transport must not own shared state");
        let session = state.session.as_mut().unwrap();
        assert_eq!(session.in_flight.unwrap().0, 1);
        session.in_flight = None;
        sent.send(()).unwrap();
        Ok(())
    });
    shared.lock().unwrap().session = Some(SearchSession::new(
        1,
        channel,
        tauri::ipc::Channel::new(|_| Ok(()))
    ));
    let (wakes, receiver) = mpsc::sync_channel(1);
    let worker = Arc::clone(&shared);
    let thread = std::thread::spawn(move || {
        run_delivery(
            &worker,
            receiver,
            &Mutex::new(crate::SettingsApplications::default())
        )
    });
    wakes.send(SearchDelivery::Wake).unwrap();
    received.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(
        shared
            .lock()
            .unwrap()
            .session
            .as_ref()
            .unwrap()
            .in_flight
            .is_none()
    );
    wakes.send(SearchDelivery::Shutdown).unwrap();
    thread.join().unwrap();
}

#[test]
fn navigation_only_payload_is_independent_of_unchanged_catalog_and_view_size() {
    let results = (0..2000)
        .map(|index| crate::SearchResult {
            instance_id: 0,
            resource_scope: None,
            extension_id: "test.extension".to_owned(),
            entry_id: format!("entry-{index}"),
            action_id: "open".to_owned(),
            actions: vec![nanika_protocol::Action::primary("open", "Open")],
            title: format!("Application {index}").into(),
            subtitle: None,
            icon: None,
            kind: "Extension".to_owned(),
            entry_type: nanika_search::CandidateKind::Action
        })
        .collect();
    let route = crate::ExtensionViewSnapshot {
        resource_scope: None,
        instance_id: 1,
        route_id: 1,
        extension_id: "test.extension".to_owned(),
        extension_name: "Test extension".into(),
        extension_icon_url: "icon.png".into(),
        generation: 1,
        view_id: "view".to_owned(),
        revision: 1,
        view: Arc::new(nanika_protocol::View::Detail {
            detail: nanika_protocol::DetailView {
                title: None,
                content: nanika_protocol::DetailContent::Text {
                    value: "detail".repeat(16000),
                    document: nanika_protocol::TextDocumentIndex::new(
                        "test.text".into(),
                        "fixture".into(),
                        &"detail".repeat(16000)
                    )
                    .unwrap()
                    .document,
                    syntax_highlighting: false
                },
                metadata: Vec::new(),
                actions: Vec::new()
            }
        })
    };
    let mut update = crate::RootSearchSnapshot {
        localization: Default::default(),
        text_invalidations: Vec::new(),
        pending_extensions: Vec::new(),
        navigation: crate::NavigationSnapshot {
            revision: 2,
            route_ids: vec![route.route_id],
            current: Some(Some(route)),
            busy: true,
            ..Default::default()
        },
        session_id: 1,
        request_id: 1,
        revision: 2,
        query: "".to_owned(),
        results: Some(results),
        result_revision: 1,
        result_offset: 0,
        total_results: 2000,
        phase: crate::SearchPhase::Ready,
        error: None,
        warnings: Vec::new()
    };
    let (output, received) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |body| {
        let tauri::ipc::InvokeResponseBody::Json(json) = body else {
            panic!("expected JSON")
        };
        output.send(json.len()).unwrap();
        Ok(())
    });
    channel.send(update.clone()).unwrap();
    let before = received.recv().unwrap();
    update.results = None;
    update.navigation.current = None;
    channel.send(update).unwrap();
    let after = received.recv().unwrap();
    assert!(before > 400_000);
    assert!(after < 300);
    println!(
        "2000 results + 96KB detail: full_payload_bytes={before}, navigation_only_bytes={after}"
    );
}

#[test]
fn stale_sessions_cannot_publish_or_acknowledge() {
    let session = SearchSession::new(
        2,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    assert!(session.authorize(1).is_err());
    assert!(session.authorize(2).is_ok());
}

#[test]
fn preparation_completion_and_navigation_wakes_do_not_reschedule_preparation() {
    let root = std::env::temp_dir().join(format!(
        "nanika-delivery-feedback-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths =
        nanika_storage::NanikaPaths::from_roots(&root, root.join("cache"), root.join("config"));
    let target = nanika_platform::target_triple();
    // A static on-demand command requires no child process or native desktop effect.
    let binary = std::env::current_exe().unwrap();
    let manifest = serde_json::json!({
        "format": "nanika-extension", "manifestVersion": 1,
        "id": "com.nanika.application", "name": "Test", "icon": "assets/icon.png",
        "version": "0.1.0", "hostApi": "^0.1", "activation": "onDemand",
        "targets": { target: {
            "entrypoint": format!("bin/{target}/{}", binary.file_name().unwrap().to_str().unwrap())
        } },
        "runtime": { "protocol": "nanika", "protocolVersion": 1 },
        "contributes": { "commands": [{
            "command": "entry", "title": "Test", "description": "Static presentation fixture",
            "action": nanika_protocol::Action::primary(
                nanika_protocol::COMMAND_EXECUTE_ACTION_ID, "Open"
            )
        }] }
    })
    .to_string();
    let runtime = nanika_host::RuntimeService::start(
        &paths,
        &[&manifest],
        &paths.app_data_root().join("resources")
    )
    .unwrap();
    let (wakes, receiver) = mpsc::sync_channel(1);
    let runtime_wakes = wakes.clone();
    runtime.set_notifier(Arc::new(move || {
        let _ = runtime_wakes.try_send(SearchDelivery::Wake);
    }));
    let (output, received) = mpsc::channel();
    let channel = tauri::ipc::Channel::new(move |body| {
        let tauri::ipc::InvokeResponseBody::Json(json) = body else {
            panic!("expected JSON")
        };
        output.send(json).unwrap();
        Ok(())
    });
    let mut session = SearchSession::new(1, channel, tauri::ipc::Channel::new(|_| Ok(())));
    session.generation = runtime.begin_query("").unwrap();
    let shared = Arc::new(Mutex::new(DesktopRuntime {
        runtime: Some(Arc::clone(&runtime)),
        session: Some(session),
        ..Default::default()
    }));
    let (prepared, preparations) = mpsc::channel();
    let worker = Arc::clone(&shared);
    let completion_wakes = wakes.clone();
    let thread = std::thread::spawn(move || {
        crate::search_delivery::run_delivery_with_preparation(
            &worker,
            receiver,
            &Mutex::new(crate::SettingsApplications::default()),
            move |_, snapshot| {
                prepared.send(snapshot.generation).unwrap();
                // Reproduce the real worker's completion notification, including
                // its arrival before the WebView acknowledges the new snapshot.
                let _ = completion_wakes.try_send(SearchDelivery::Wake);
            }
        );
    });
    let _ = wakes.try_send(SearchDelivery::Wake);
    loop {
        let update = received.recv_timeout(Duration::from_secs(2)).unwrap();
        if update.contains("\"phase\":\"ready\"") {
            break;
        }
        shared.lock().unwrap().session.as_mut().unwrap().in_flight = None;
        let _ = wakes.try_send(SearchDelivery::Wake);
    }
    let first = preparations.recv_timeout(Duration::from_secs(1)).unwrap();
    let repeated_before_ack = preparations.recv_timeout(Duration::from_millis(50)).is_ok();
    {
        let mut state = shared.lock().unwrap();
        let session = state.session.as_mut().unwrap();
        session.in_flight = None;
        session.navigation.revision += 1;
    }
    wakes.send(SearchDelivery::Wake).unwrap();
    received.recv_timeout(Duration::from_secs(1)).unwrap();
    let repeated_for_navigation = preparations.recv_timeout(Duration::from_millis(50)).is_ok();
    let result_revision = {
        let mut state = shared.lock().unwrap();
        let session = state.session.as_mut().unwrap();
        session.in_flight = None;
        let mut previous = (**session.delivered.as_ref().unwrap()).clone();
        previous.pending_extensions = vec!["completed.extension".into()];
        session.delivered = Some(Arc::new(previous));
        session.result_revision
    };
    wakes.send(SearchDelivery::Wake).unwrap();
    let progress: serde_json::Value =
        serde_json::from_str(&received.recv_timeout(Duration::from_secs(1)).unwrap()).unwrap();
    assert_eq!(progress["resultRevision"], result_revision);
    assert!(
        progress.get("results").is_none(),
        "progress must not resend unchanged rows"
    );
    assert_eq!(progress["pendingExtensions"], serde_json::json!([]));
    assert!(
        preparations.try_recv().is_err(),
        "progress must not prepare icons again"
    );
    {
        let mut state = shared.lock().unwrap();
        let session = state.session.as_mut().unwrap();
        session.in_flight = None;
        // The WebView has the same reviewed target with an older icon payload.
        let mut previous = (**session.delivered.as_ref().unwrap()).clone();
        assert_eq!(previous.results.len(), 1);
        let mut rows = previous.results.to_vec();
        rows[0].candidate = rows[0]
            .candidate
            .clone()
            .with_icon(Some(nanika_protocol::IconSource::Empty));
        previous.results = rows.into();
        session.delivered = Some(Arc::new(previous));
    }
    wakes.send(SearchDelivery::Wake).unwrap();
    let presentation: serde_json::Value =
        serde_json::from_str(&received.recv_timeout(Duration::from_secs(1)).unwrap()).unwrap();
    assert_eq!(presentation["resultRevision"], result_revision);
    assert_eq!(presentation["results"][0]["title"], "Test");
    assert_eq!(
        preparations.recv_timeout(Duration::from_secs(1)).unwrap(),
        first
    );
    let (generation, request_id, delivered) = {
        let mut state = shared.lock().unwrap();
        state.localization = state
            .localization
            .updated(
                nanika_localization::LanguagePreference::SimplifiedChinese,
                None
            )
            .unwrap();
        let session = state.session.as_mut().unwrap();
        session.in_flight = None;
        (
            session.generation,
            session.request_id,
            session.delivered.clone().unwrap()
        )
    };
    wakes.send(SearchDelivery::Wake).unwrap();
    let localized: serde_json::Value =
        serde_json::from_str(&received.recv_timeout(Duration::from_secs(1)).unwrap()).unwrap();
    assert_eq!(localized["localization"]["locale"], "zh-Hans");
    assert_eq!(localized["resultRevision"], result_revision);
    assert!(localized.get("results").is_none());
    assert!(
        preparations.try_recv().is_err(),
        "localization must not schedule icon or catalog work"
    );
    {
        let state = shared.lock().unwrap();
        let session = state.session.as_ref().unwrap();
        assert_eq!(session.generation, generation);
        assert!(
            session
                .authorize_result(request_id, result_revision)
                .is_ok()
        );
        assert!(Arc::ptr_eq(session.delivered.as_ref().unwrap(), &delivered));
    }
    // Historical usage failures must not poison a new query or recreate the fatal UI.
    runtime
        .record_execution("missing.extension", "entry", "open", "query")
        .unwrap()
        .wait()
        .unwrap_err();
    assert!(runtime.storage_failure().is_some());
    let next = {
        let mut state = shared.lock().unwrap();
        let session = state.session.as_mut().unwrap();
        session.in_flight = None;
        session.delivered = None;
        session.generation = runtime.begin_query("new query").unwrap();
        session.generation
    };
    let _ = wakes.try_send(SearchDelivery::Wake);
    loop {
        let update = received.recv_timeout(Duration::from_secs(2)).unwrap();
        if update.contains("\"phase\":\"ready\"") {
            break;
        }
        shared.lock().unwrap().session.as_mut().unwrap().in_flight = None;
        let _ = wakes.try_send(SearchDelivery::Wake);
    }
    let next_prepared = preparations.recv_timeout(Duration::from_secs(1)).unwrap();
    wakes.send(SearchDelivery::Shutdown).unwrap();
    thread.join().unwrap();
    drop(shared);
    drop(runtime);
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        !repeated_before_ack,
        "completion must not create a feedback loop"
    );
    assert!(
        !repeated_for_navigation,
        "view updates must not prepare root entries again"
    );
    assert_ne!(first, next);
    assert_eq!(
        next_prepared, next,
        "a new query still prepares its results"
    );
}

#[test]
fn result_ranges_reject_stale_queries_rankings_sessions_and_reordered_scrolls() {
    let mut session = SearchSession::new(
        3,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    session.request_id = 4;
    session.result_revision = 5;
    let request = |session_id, request_id, result_revision, range_id, offset, count| {
        crate::ReadResultsRequest {
            session_id,
            request_id,
            result_revision,
            range_id,
            offset,
            count
        }
    };
    session
        .request_range(request(3, 4, 5, 2, 49_980, 20))
        .unwrap();
    assert_eq!(session.result_range, (49_980, 20));
    session.request_range(request(3, 4, 5, 1, 0, 20)).unwrap();
    session.request_range(request(3, 3, 5, 3, 0, 20)).unwrap();
    session.request_range(request(3, 4, 4, 4, 0, 20)).unwrap();
    assert_eq!(session.result_range, (49_980, 20));
    assert_eq!(
        session.request_range(request(2, 4, 5, 5, 0, 20)).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::SessionUnavailable
        ))
    );
    assert_eq!(
        session
            .request_range(request(3, 4, 5, 6, usize::MAX, 20))
            .err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::InvalidResultRange
        ))
    );
    assert_eq!(
        session.request_range(request(3, 4, 5, 7, 0, 0)).err(),
        Some(nanika_host::OperationError::new(
            nanika_host::OperationErrorCode::InvalidResultRange
        ))
    );
    session
        .request_range(request(3, 4, 5, 8, 0, 100_000))
        .unwrap();
    assert_eq!(
        session.result_range,
        (0, 100_000),
        "window size is not a total-catalog quota"
    );
}

#[test]
fn queued_replacement_does_not_authorize_an_action_from_the_previous_visible_result() {
    let mut session = SearchSession::new(
        1,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    session.request_id = 3;
    session.result_revision = 4;
    assert!(session.authorize_result(3, 4).is_ok());
    session.revision += 1;
    assert!(
        session.authorize_result(3, 4).is_ok(),
        "viewport delivery keeps the same result authority"
    );
    session.result_revision += 1;
    assert!(
        session.authorize_result(3, 4).is_err(),
        "same query does not authorize a superseded ranking"
    );
    assert!(session.authorize_result(2, 5).is_err());
}
