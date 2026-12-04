use std::sync::{Arc, mpsc};
use std::time::Duration;

use nanika_protocol::{
    ExtensionStateFailureKind as Failure, ExtensionStateRequest as Request,
    ExtensionStateResponse as Response, Message
};
use serde_json::json;

use crate::{
    ExtensionInstance, ExtensionStateAccess, ExtensionStateDispatcher, ExtensionStateWorker
};

#[test]
fn instance_state_round_trips_and_conflicts_without_view_authority() {
    _with_root(|root| {
        let access = _access(root, true);
        let instance = Arc::new(ExtensionInstance::new());
        let (input, output) = mpsc::sync_channel(16);
        let (worker, dispatcher) = ExtensionStateWorker::spawn(
            "com.nanika.chat".into(),
            instance.clone(),
            Some(access),
            input
        )
        .unwrap();
        dispatcher
            .dispatch(
                "save".into(),
                Request::Replace {
                    expected_revision: 0,
                    value: json!({"id": "native"})
                }
            )
            .unwrap();
        assert_eq!(_response(&output), Response::Replaced { revision: 1 });
        dispatcher
            .dispatch(
                "retry".into(),
                Request::Replace {
                    expected_revision: 0,
                    value: json!({"id": "other"})
                }
            )
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Conflict {
                current_revision: 1
            }
        );
        dispatcher
            .dispatch("read".into(), Request::Read {})
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Read {
                schema_version: 1,
                revision: 1,
                value: json!({"id": "native"})
            }
        );
        instance.retire();
        dispatcher
            .dispatch(
                "late".into(),
                Request::Replace {
                    expected_revision: 1,
                    value: json!({"id": "late"})
                }
            )
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Failed {
                kind: Failure::StaleInstance
            }
        );
        drop(dispatcher);
        worker.join().unwrap();
        let saved = nanika_storage::ExtensionStateStore::open(
            &root.join("state.db"),
            "com.nanika.chat",
            512
        )
        .unwrap()
        .read()
        .unwrap();
        assert_eq!(saved.revision, 1);
    });
}

#[test]
fn undeclared_and_read_only_instances_cannot_write() {
    _with_root(|root| {
        for access in [None, Some(_access(root, false))] {
            let (input, output) = mpsc::sync_channel(16);
            let (worker, dispatcher) = ExtensionStateWorker::spawn(
                "com.nanika.chat".into(),
                Arc::new(ExtensionInstance::new()),
                access,
                input
            )
            .unwrap();
            dispatcher
                .dispatch(
                    "save".into(),
                    Request::Replace {
                        expected_revision: 0,
                        value: json!({"id": "native"})
                    }
                )
                .unwrap();
            assert_eq!(
                _response(&output),
                Response::Failed {
                    kind: Failure::PermissionDenied
                }
            );
            drop(dispatcher);
            worker.join().unwrap();
            assert!(!root.join("state.db").exists());
        }
    });
}

#[test]
fn schema_and_safe_revision_validation_precede_storage_admission() {
    _with_root(|root| {
        let (input, output) = mpsc::sync_channel(16);
        let (worker, dispatcher) = ExtensionStateWorker::spawn(
            "com.nanika.chat".into(),
            Arc::new(ExtensionInstance::new()),
            Some(_access(root, true)),
            input
        )
        .unwrap();
        for value in [
            json!({"transcript": "rejected"}),
            json!({"id": "x".repeat(129)}),
            json!([])
        ] {
            dispatcher
                .dispatch(
                    "invalid".into(),
                    Request::Replace {
                        expected_revision: 0,
                        value
                    }
                )
                .unwrap();
            assert_eq!(
                _response(&output),
                Response::Failed {
                    kind: Failure::InvalidValue
                }
            );
        }
        dispatcher
            .dispatch(
                "unsafe-revision".into(),
                Request::Replace {
                    expected_revision: u64::MAX,
                    value: json!({})
                }
            )
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Failed {
                kind: Failure::InvalidRequest
            }
        );
        assert!(dispatcher.dispatch("\n".into(), Request::Read {}).is_err());
        drop(dispatcher);
        worker.join().unwrap();
        assert!(!root.join("state.db").exists());
    });
}

#[test]
fn full_queue_returns_busy_and_retired_queued_work_cannot_open_storage() {
    _with_root(|root| {
        let instance = Arc::new(ExtensionInstance::new());
        let access = _access(root, true);
        let (input, output) = mpsc::sync_channel(16);
        let (pending, queued) = mpsc::sync_channel(1);
        let dispatcher = ExtensionStateDispatcher {
            connected: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            pending,
            input,
            instance: instance.clone(),
            access: Some(access.clone())
        };
        dispatcher
            .dispatch("queued".into(), Request::Read {})
            .unwrap();
        dispatcher
            .dispatch("overflow".into(), Request::Read {})
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Failed {
                kind: Failure::Busy
            }
        );
        let operation = queued.recv().unwrap();
        instance.retire();
        let response = ExtensionStateWorker::_execute(
            "com.nanika.chat",
            &instance,
            &dispatcher.connected,
            Some(&access),
            &mut None,
            operation.request
        );
        assert_eq!(
            response,
            Response::Failed {
                kind: Failure::StaleInstance
            }
        );
        assert!(!root.join("state.db").exists());
    });
}

#[test]
fn connection_loss_rejects_state_work_without_retiring_lifecycle_authority() {
    _with_root(|root| {
        let instance = Arc::new(ExtensionInstance::new());
        let (input, output) = mpsc::sync_channel(16);
        let (worker, dispatcher) = ExtensionStateWorker::spawn(
            "com.nanika.chat".into(),
            instance.clone(),
            Some(_access(root, true)),
            input
        )
        .unwrap();
        dispatcher
            .connected
            .store(false, std::sync::atomic::Ordering::Release);
        dispatcher
            .dispatch("disconnected".into(), Request::Read {})
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Failed {
                kind: Failure::StaleInstance
            }
        );
        assert!(instance.is_active());
        drop(dispatcher);
        worker.join().unwrap();
        assert!(!root.join("state.db").exists());
    });
}

#[test]
fn declared_historical_state_can_be_migrated_but_not_written_back() {
    _with_root(|root| {
        let mut access = _access(root, true);
        let legacy = access.declaration.schema.clone();
        let mut store =
            nanika_storage::ExtensionStateStore::open(&access.database, "com.nanika.chat", 512)
                .unwrap();
        store.replace(0, 1, &json!({"id":"original"})).unwrap();
        access.declaration.schema_version = 2;
        access
            .declaration
            .readable_schemas
            .insert("1".into(), legacy);
        access.declaration.schema = serde_json::from_value(
            json!({"type":"object","properties":{"renamed":{"type":"string","maxLength":128}}})
        )
        .unwrap();
        let (input, output) = mpsc::sync_channel(16);
        let (worker, dispatcher) = ExtensionStateWorker::spawn(
            "com.nanika.chat".into(),
            Arc::new(ExtensionInstance::new()),
            Some(access),
            input
        )
        .unwrap();
        dispatcher
            .dispatch("read".into(), Request::Read {})
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Read {
                schema_version: 1,
                revision: 1,
                value: json!({"id":"original"})
            }
        );
        dispatcher
            .dispatch(
                "invalid".into(),
                Request::Replace {
                    expected_revision: 1,
                    value: json!({"id":"original"})
                }
            )
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Failed {
                kind: Failure::InvalidValue
            }
        );
        assert_eq!(store.read().unwrap().revision, 1);
        dispatcher
            .dispatch(
                "migrate".into(),
                Request::Replace {
                    expected_revision: 1,
                    value: json!({"renamed":"original"})
                }
            )
            .unwrap();
        assert_eq!(_response(&output), Response::Replaced { revision: 2 });
        assert_eq!(store.read().unwrap().schema_version, 2);
        dispatcher
            .dispatch(
                "retry".into(),
                Request::Replace {
                    expected_revision: 1,
                    value: json!({"renamed":"original"})
                }
            )
            .unwrap();
        assert_eq!(
            _response(&output),
            Response::Conflict {
                current_revision: 2
            }
        );
        drop(dispatcher);
        worker.join().unwrap();
    });
}

fn _response(output: &mpsc::Receiver<crate::ExtensionWrite>) -> Response {
    let write = output.recv_timeout(Duration::from_secs(3)).unwrap();
    let Message::StateResponse { response, .. } = write.message else {
        panic!("expected state response");
    };
    response
}

fn _access(root: &std::path::Path, writable: bool) -> ExtensionStateAccess {
    ExtensionStateAccess {
        database: root.join("state.db"),
        declaration: serde_json::from_value(json!({"schemaVersion": 1, "maxBytes": 512, "schema": {"type": "object", "properties": {"id": {"type": "string", "maxLength": 128}}}})).unwrap(),
        writable
    }
}

fn _with_root(test: impl FnOnce(&std::path::Path)) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "nanika-state-worker-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    test(&root);
    std::fs::remove_dir_all(root).unwrap();
}
