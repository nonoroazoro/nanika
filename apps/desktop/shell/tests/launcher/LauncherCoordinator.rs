use std::sync::{Arc, mpsc};
use std::time::Duration;

use nanika_host::{OperationError, OperationErrorCode as Code, PreferredWindowSize};
use nanika_localization::LocalizationSnapshot;

use super::LauncherCoordinator;
use crate::ShellLifecycle;
use crate::launcher::{ExtensionViewSnapshot, ReadTextRequest};

fn _detail_view(doc: &str) -> nanika_protocol::View {
    nanika_protocol::View::Detail {
        detail: nanika_protocol::DetailView {
            title: None,
            content: nanika_protocol::DetailContent::Text {
                value: "body".into(),
                document: nanika_protocol::TextDocumentIndex::new(doc.into(), "r1".into(), "body")
                    .unwrap()
                    .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: Vec::new()
        }
    }
}

fn _extension(id: &str) -> nanika_host::RuntimeExtensionInfo {
    nanika_host::RuntimeExtensionInfo {
        preferred_window_size: PreferredWindowSize::Compact,
        resource_scope: None,
        id: id.into(),
        name: "Text".into(),
        name_search_values: vec!["Text".into()],
        configuration_search_values: Default::default(),
        enabled: true,
        pending: false,
        state: nanika_host::RuntimeExtensionState::Ready,
        instance_id: Some(1),
        lifecycle_error: None,
        configuration_error: None,
        icon: "icon.png".into(),
        icon_hash: None
    }
}

fn _revoke_text(coordinator: &LauncherCoordinator, extension_id: &str, instance_id: u64) {
    crate::launcher::view_invalidation_delivery::revoke_session_texts(
        &coordinator._shared,
        Some(&coordinator._text_signal),
        &[nanika_host::RuntimeViewInvalidation {
            extension_id: extension_id.into(),
            instance_id,
            text: nanika_protocol::TextInvalidation { documents: None }
        }]
    );
}

fn _push_text_route(
    coordinator: &LauncherCoordinator,
    instance_id: u64,
    view_id: &str,
    doc: &str
) -> ExtensionViewSnapshot {
    let snapshot = {
        let mut state = coordinator._shared.lock().unwrap();
        let session = state.session.as_mut().unwrap();
        session
            .navigation
            .apply(
                &_extension("com.nanika.readtext"),
                instance_id,
                1,
                nanika_protocol::NavigationEffect::Push {
                    view_id: view_id.into(),
                    revision: 1,
                    view: Box::new(_detail_view(doc))
                }
            )
            .unwrap();
        session.navigation.stack.last().unwrap().snapshot.clone()
    };
    coordinator._text_waker()();
    snapshot
}

fn _setup_session(timeout: Duration) -> (Arc<ShellLifecycle>, Arc<LauncherCoordinator>, u64) {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let coordinator = Arc::new(
        LauncherCoordinator::with_text_read_timeout(
            Arc::clone(&lifecycle),
            LocalizationSnapshot::default(),
            timeout
        )
        .unwrap()
    );
    let snapshot = coordinator
        .open_session(
            tauri::ipc::Channel::new(|_| Ok(())),
            tauri::ipc::Channel::new(|_| Ok(()))
        )
        .unwrap();
    (lifecycle, coordinator, snapshot.session_id)
}

fn _sample_chunk(doc: &str) -> nanika_protocol::SourceChunk {
    nanika_protocol::SourceChunk::Text {
        chunk: nanika_protocol::TextChunk {
            document_id: doc.into(),
            revision: "r1".into(),
            index: 0,
            value: "hello".into()
        }
    }
}

#[test]
fn read_text_wakes_immediately_on_revocation_route_change_close_shutdown_and_timeout() {
    // Cases 1-4 & 6: Blocking `_wait_text_read` wakes immediately on revocation, route change,
    // close_session, shutdown, and normal reply without sleeping to deadline.
    for trigger in ["revocation", "route_change", "close", "shutdown", "reply"] {
        let (lifecycle, coordinator, session_id) = _setup_session(Duration::from_secs(5));
        let route = _push_text_route(&coordinator, 1, "v1", "doc");
        let req = ReadTextRequest {
            session_id,
            route_id: route.route_id,
            read: nanika_protocol::TextRead {
                document_id: "doc".into(),
                revision: "r1".into(),
                index: 0
            }
            .into()
        };
        let (tx, rx) = mpsc::channel();
        let seen = coordinator._text_signal.version();
        let reader_coord = Arc::clone(&coordinator);
        let reader_route = route.clone();
        let ready = Arc::new(std::sync::Barrier::new(2));
        let reader_ready = Arc::clone(&ready);
        let (done_tx, done_rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            reader_ready.wait();
            done_tx
                .send(reader_coord._wait_text_read(&req, &reader_route, rx, seen))
                .unwrap();
        });
        ready.wait();

        match trigger {
            "revocation" => {
                _revoke_text(&coordinator, "com.nanika.readtext", 1);
                let err = done_rx
                    .recv_timeout(Duration::from_millis(300))
                    .unwrap()
                    .unwrap_err();
                assert!(matches!(
                    err,
                    OperationError::Host {
                        code: Code::TextSourceChanged,
                        ..
                    }
                ));
            }
            "route_change" => {
                _push_text_route(&coordinator, 1, "v2", "doc2");
                let err = done_rx
                    .recv_timeout(Duration::from_millis(300))
                    .unwrap()
                    .unwrap_err();
                assert!(matches!(
                    err,
                    OperationError::Host {
                        code: Code::TextSourceChanged,
                        ..
                    }
                ));
            }
            "close" => {
                coordinator.close_session(session_id);
                let err = done_rx
                    .recv_timeout(Duration::from_millis(300))
                    .unwrap()
                    .unwrap_err();
                assert_eq!(err, OperationError::new(Code::SessionUnavailable));
            }
            "shutdown" => {
                assert!(lifecycle.begin_shutdown());
                coordinator.shutdown();
                let err = done_rx
                    .recv_timeout(Duration::from_millis(300))
                    .unwrap()
                    .unwrap_err();
                assert_eq!(err, OperationError::new(Code::ApplicationShuttingDown));
            }
            "reply" => {
                let expected = _sample_chunk("doc");
                let wake = coordinator._text_waker();
                tx.send(Ok(expected.clone())).unwrap();
                wake();
                let chunk = done_rx
                    .recv_timeout(Duration::from_millis(300))
                    .unwrap()
                    .unwrap();
                assert_eq!(chunk, expected);
            }
            _ => unreachable!()
        }
        drop(tx);
        reader.join().unwrap();
        coordinator.shutdown();
    }

    // Case 5: Pre-delivered chunk still rejects when revoked before `_wait_text_read` validates authority.
    let (_lifecycle, coordinator, session_id) = _setup_session(Duration::from_secs(5));
    let route = _push_text_route(&coordinator, 1, "v1", "doc");
    let req = ReadTextRequest {
        session_id,
        route_id: route.route_id,
        read: nanika_protocol::TextRead {
            document_id: "doc".into(),
            revision: "r1".into(),
            index: 0
        }
        .into()
    };
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(_sample_chunk("doc"))).unwrap();
    _revoke_text(&coordinator, "com.nanika.readtext", 1);
    let revoked = coordinator
        ._wait_text_read(&req, &route, rx, coordinator._text_signal.version())
        .unwrap_err();
    assert!(matches!(
        revoked,
        OperationError::Host {
            code: Code::TextSourceChanged,
            ..
        }
    ));
    coordinator.shutdown();

    // Case 7: Short deadline returns TextReadTimeout with live sender and no reply.
    let (_lifecycle, timeout_coordinator, session_id) = _setup_session(Duration::from_millis(40));
    let route = _push_text_route(&timeout_coordinator, 1, "v1", "doc");
    let req = ReadTextRequest {
        session_id,
        route_id: route.route_id,
        read: nanika_protocol::TextRead {
            document_id: "doc".into(),
            revision: "r1".into(),
            index: 0
        }
        .into()
    };
    let (_tx, rx) = mpsc::channel();
    let err = timeout_coordinator
        ._wait_text_read(&req, &route, rx, timeout_coordinator._text_signal.version())
        .unwrap_err();
    assert_eq!(err, OperationError::new(Code::TextReadTimeout));
    timeout_coordinator.shutdown();
}

#[test]
fn apply_navigation_returns_extension_unavailable_when_instance_is_stale() {
    let root = std::env::temp_dir().join(format!(
        "nanika-nav-stale-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let paths = nanika_storage::NanikaPaths::from_roots(&root, root.join("cache"));
    let runtime =
        nanika_host::RuntimeService::start(&paths, &[], &paths.app_data_root().join("resources"))
            .unwrap();
    let (_lifecycle, coordinator, session_id) = _setup_session(Duration::from_secs(1));
    let err = coordinator
        ._apply_navigation(
            session_id,
            &runtime,
            ("com.nanika.missing", 99, 1),
            nanika_protocol::NavigationEffect::Pop,
            None,
            false
        )
        .unwrap_err();
    assert_eq!(err, OperationError::new(Code::ExtensionUnavailable));
    coordinator.shutdown();
    runtime.shutdown();
    let _ = std::fs::remove_dir_all(root);
}
