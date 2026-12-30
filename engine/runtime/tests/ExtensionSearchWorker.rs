use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use nanika_extension_package::{
    CommandContribution, ExtensionContributions, RootSearchContribution, ViewContribution
};

use crate::{
    ExtensionSearchState, ExtensionViewRequest, ExtensionViewRequestKind, ExtensionWork,
    contribution_candidates, next_work, queue_view_invalidation
};

#[test]
fn view_invalidations_coalesce_all_view_changes_per_instance() {
    let pending = Mutex::new(std::collections::HashMap::new());
    queue_view_invalidation(
        &pending,
        "extension.one",
        1,
        nanika_protocol::TextInvalidation::default()
    );
    queue_view_invalidation(
        &pending,
        "extension.one",
        1,
        nanika_protocol::TextInvalidation::default()
    );
    queue_view_invalidation(
        &pending,
        "extension.two",
        2,
        nanika_protocol::TextInvalidation::default()
    );
    let pending = pending.lock().unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(pending["extension.one"].instance_id, 1);
    assert_eq!(pending["extension.two"].instance_id, 2);
}

#[test]
fn failed_instance_rejects_further_work_and_leaves_restart_to_the_runtime_owner() {
    let owner = nanika_search::SearchOwner::spawn(Default::default()).unwrap();
    let search = owner.handle();
    let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let starts = Arc::clone(&attempts);
    let coordinator = crate::ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "test.extension",
            crate::ExtensionRuntimeSource {
                state_access: None,
                localization: None,
                activation: nanika_extension_package::ExtensionActivation::OnDemand,
                start: Box::new(move || {
                    starts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Err(std::io::Error::other("fixture activation failure"))
                })
            },
            search.clone(),
            ExtensionContributions {
                commands: vec![CommandContribution {
                    action: nanika_protocol::Action::primary(
                        nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                        "Run"
                    ),
                    command: "test.command".to_owned(),
                    title: "Test".to_owned().into(),
                    description: "Test command".to_owned().into(),
                    category: None,
                    keywords: Vec::new(),
                    icon: None
                }],
                ..Default::default()
            },
            Default::default()
        )
        .unwrap();
    assert_eq!(coordinator.ready_extension_ids(), ["test.extension"]);
    for _ in 0..2 {
        let error = match coordinator.invoke(
            "test.extension",
            coordinator.instance_id("test.extension").unwrap(),
            1,
            "test.command",
            "command.execute"
        ) {
            Ok(receipt) => receipt
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap_err()
                .to_string(),
            Err(error) => error.to_string()
        };
        assert!(error.contains("fixture activation failure"));
    }
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(coordinator.ready_extension_ids().is_empty());
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn view_event_wakes_an_idle_worker() {
    let state = Arc::new((Mutex::new(ExtensionSearchState::default()), Condvar::new()));
    let worker_state = Arc::clone(&state);
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let work = next_work(&worker_state);
        sender.send(work).expect("work result should send");
    });

    let (lock, ready) = &*state;
    lock.lock()
        .unwrap_or_else(|error| error.into_inner())
        .view_events
        .push_back(ExtensionViewRequest {
            completion: mpsc::channel().0,
            request_id: 1,
            generation: 2,
            view_id: "test.view".to_owned(),
            revision: 3,
            kind: ExtensionViewRequestKind::Close
        });
    ready.notify_one();

    let work = receiver
        .recv_timeout(Duration::from_millis(250))
        .expect("view event should wake the worker");
    assert!(matches!(work, Some(ExtensionWork::ViewEvent(_))));
    worker.join().expect("worker should stop");
}

#[test]
fn latest_visible_entry_hint_is_coalesced_behind_a_query() {
    let state = Arc::new((Mutex::new(ExtensionSearchState::default()), Condvar::new()));
    {
        let mut pending = state.0.lock().unwrap();
        pending.query = Some(crate::ExtensionSearchQuery {
            generation: 4,
            query: "mail".to_owned()
        });
        pending.entry_preparation = Some((3, vec!["old".to_owned()]));
        pending.entry_preparation = Some((4, vec!["visible".to_owned()]));
    }
    assert!(matches!(next_work(&state), Some(ExtensionWork::Query(_))));
    assert!(matches!(
        next_work(&state),
        Some(ExtensionWork::PrepareEntries {
            generation: 4,
            entry_ids,
        }) if entry_ids == ["visible"]
    ));
}

#[test]
fn static_contribution_candidates_preserve_type_and_declared_metadata() {
    let candidates = contribution_candidates(
        &ExtensionContributions {
            commands: vec![CommandContribution {
                action: nanika_protocol::Action::primary(
                    nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                    "Run"
                ),
                command: "example.open".to_owned(),
                title: "Open Example".to_owned().into(),
                description: "Open the example view.".to_owned().into(),
                category: Some("Example".to_owned().into()),
                keywords: vec!["sample".to_owned().into()],
                icon: Some("assets/command.png".to_owned())
            }],
            views: vec![ViewContribution {
                id: "example.view".to_owned(),
                title: "Example View".to_owned().into(),
                description: "Browse examples.".to_owned().into(),
                category: None,
                keywords: Vec::new(),
                icon: None
            }],
            configuration: None,
            root_search: Some(RootSearchContribution::default())
        },
        &Default::default()
    );

    assert_eq!(candidates.len(), 2);
    assert_eq!(
        candidates[0].aliases,
        ["sample", "Open the example view.", "Example"].map(nanika_protocol::LocalizedText::from)
    );
    assert_eq!(
        candidates[0].icon,
        Some(nanika_protocol::IconSource::Package {
            path: "assets/command.png".to_owned()
        })
    );
    assert_eq!(candidates[0].kind, nanika_protocol::CandidateKind::Action);
    assert_eq!(candidates[1].entry_id, "example.view");
    assert_eq!(candidates[1].kind, nanika_protocol::CandidateKind::View);
    assert_eq!(
        candidates[1].action_id,
        nanika_protocol::VIEW_OPEN_ACTION_ID
    );
}

#[test]
fn dormant_localized_contributions_match_both_languages_without_starting_the_extension() {
    use nanika_localization::{ResourceSet, SupportedLocale};
    use nanika_protocol::message;
    let resources = ResourceSet::new(SupportedLocale::English, [
        (SupportedLocale::English, vec![("en.ftl".into(), "title = Empty Trash\ndescription = Empty discarded items\ncategory = System\nalias = Delete".into())]),
        (SupportedLocale::SimplifiedChinese, vec![("zh-Hans.ftl".into(), "title = 清倒废纸篓\ndescription = 删除丢弃的项目\ncategory = 系统\nalias = 删除".into())])
    ].into(), true).unwrap();
    let owner = nanika_search::SearchOwner::spawn(Default::default()).unwrap();
    let handle = owner.handle();
    let coordinator = crate::ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "example.localized",
            crate::ExtensionRuntimeSource {
                state_access: None,
                localization: Some(Arc::new(resources)),
                activation: nanika_extension_package::ExtensionActivation::OnDemand,
                start: Box::new(|| {
                    panic!("searching static contributions must not start the extension")
                })
            },
            handle.clone(),
            ExtensionContributions {
                commands: vec![CommandContribution {
                    action: nanika_protocol::Action::primary(
                        nanika_protocol::COMMAND_EXECUTE_ACTION_ID,
                        message("title", [])
                    ),
                    command: "empty".into(),
                    title: message("title", []),
                    description: message("description", []),
                    category: Some(message("category", [])),
                    keywords: vec![message("alias", [])],
                    icon: None
                }],
                ..Default::default()
            },
            Default::default()
        )
        .unwrap();
    for query in [
        "Trash",
        "废纸篓",
        "feizhilou",
        "Delete",
        "删除",
        "System",
        "系统"
    ] {
        let generation = handle.begin_query(query).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(snapshot) = handle
                .latest_snapshot()
                // Query admission may precede the queued static catalog publication.
                .filter(|s| s.generation == generation && !s.results.is_empty())
            {
                assert_eq!(snapshot.results.len(), 1, "{query}");
                let candidate = &snapshot.results[0].candidate;
                assert_eq!(candidate.entry_id(), "empty");
                assert_eq!(candidate.title(), &message("title", []));
                assert_eq!(
                    candidate.subtitle(),
                    Some(&nanika_protocol::CandidateSubtitle::Label(message(
                        "category",
                        []
                    )))
                );
                break;
            }
            assert!(std::time::Instant::now() < deadline, "{query}");
            std::thread::yield_now();
        }
    }
    assert_eq!(coordinator.ready_extension_ids(), ["example.localized"]);
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn worker_exit_completes_every_queued_refresh_with_an_error() {
    let state = Arc::new((Mutex::new(ExtensionSearchState::default()), Condvar::new()));
    let mut completions = Vec::new();
    for request_id in 1..=2 {
        let (completion, receiver) = mpsc::sync_channel(1);
        state
            .0
            .lock()
            .unwrap()
            .refreshes
            .push_back(crate::ExtensionRefresh {
                request_id,
                generation: 1,
                completion
            });
        completions.push(receiver);
    }
    drop(crate::ExtensionWorkerLifetime {
        state,
        notifier: Arc::new(Mutex::new(None))
    });
    for completion in completions {
        let error = completion
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap_err();
        assert_eq!(
            error,
            crate::OperationError::new(crate::OperationErrorCode::RefreshUnconfirmed)
        );
    }
}

#[test]
fn worker_panic_is_a_failed_stop() {
    let owner = nanika_search::SearchOwner::spawn(Default::default()).unwrap();
    let coordinator = crate::ExtensionSearchCoordinator::new();
    coordinator
        .register_source(
            "test.panic",
            crate::ExtensionRuntimeSource {
                state_access: None,
                localization: None,
                activation: nanika_extension_package::ExtensionActivation::Startup,
                start: Box::new(|| panic!("fixture factory panic"))
            },
            owner.handle(),
            Default::default(),
            Default::default()
        )
        .unwrap();
    let worker = coordinator.worker("test.panic").unwrap();
    assert_eq!(
        worker.wait_stopped().unwrap_err().error,
        crate::OperationError::new(crate::OperationErrorCode::ExtensionStopUnconfirmed)
    );
    assert_eq!(worker.lifecycle().0, crate::RuntimeExtensionState::Failed);
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn dormant_worker_defers_start_until_invocation_across_configuration_updates() {
    let owner = nanika_search::SearchOwner::spawn(Default::default()).unwrap();
    let coordinator = crate::ExtensionSearchCoordinator::new();
    let (started, received) = mpsc::sync_channel(1);
    coordinator
        .register_source(
            "test.configuration",
            crate::ExtensionRuntimeSource {
                state_access: None,
                localization: None,
                activation: nanika_extension_package::ExtensionActivation::OnDemand,
                start: Box::new(move || {
                    started.send(()).unwrap();
                    Err(std::io::Error::other("fixture activation failure"))
                })
            },
            owner.handle(),
            Default::default(),
            Default::default()
        )
        .unwrap();
    let configuration = nanika_protocol::ExtensionConfiguration::new(
        [("value".into(), serde_json::json!(42))]
            .into_iter()
            .collect()
    );
    let (completion, applied) = mpsc::sync_channel(1);
    assert!(
        coordinator
            .apply_configuration(
                "test.configuration",
                "configuration",
                configuration,
                false,
                Arc::new(|_| {}),
                completion
            )
            .unwrap()
    );
    assert!(matches!(
        applied
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap(),
        crate::ConfigurationApplication::Deferred
    ));
    assert!(received.try_recv().is_err());
    let instance = coordinator.instance_id("test.configuration").unwrap();
    let result = coordinator
        .invoke("test.configuration", instance, 1, "entry", "action")
        .unwrap();
    assert!(
        result
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .is_err()
    );
    received.recv_timeout(Duration::from_secs(2)).unwrap();
    coordinator.shutdown();
    owner.shutdown();
}

#[test]
fn active_refresh_allows_queries_but_serializes_catalog_mutations() {
    let state = Arc::new((Mutex::new(ExtensionSearchState::default()), Condvar::new()));
    {
        let mut inner = state.0.lock().unwrap();
        inner.refresh_pending = true;
        inner.refreshes.push_back(crate::ExtensionRefresh {
            request_id: 1,
            generation: 1,
            completion: mpsc::sync_channel(1).0
        });
        inner.query = Some(crate::ExtensionSearchQuery {
            generation: 2,
            query: "new input".to_owned()
        });
    }
    assert!(
        matches!(next_work(&state), Some(ExtensionWork::Query(query)) if query.generation == 2)
    );
    {
        let mut inner = state.0.lock().unwrap();
        assert_eq!(inner.refreshes.len(), 1);
        inner.refresh_pending = false;
    }
    assert!(matches!(next_work(&state), Some(ExtensionWork::Refresh(_))));
    assert!(state.0.lock().unwrap().refresh_pending);
}

#[test]
fn full_queue_fails_non_coalescable_operations_fast_while_queries_and_text_reads_coalesce() {
    let owner = nanika_search::SearchOwner::spawn(Default::default()).unwrap();
    let coordinator = crate::ExtensionSearchCoordinator::new();
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel::<()>(1);
    coordinator
        .register_source(
            "test.busy",
            crate::ExtensionRuntimeSource {
                state_access: None,
                localization: None,
                activation: nanika_extension_package::ExtensionActivation::OnDemand,
                start: Box::new(move || {
                    let _ = started_tx.send(());
                    let _ = release_rx.recv_timeout(Duration::from_secs(5));
                    Err(std::io::Error::other("held during activation"))
                })
            },
            owner.handle(),
            Default::default(),
            Default::default()
        )
        .unwrap();
    let worker = coordinator.worker("test.busy").unwrap();
    let instance = coordinator.instance_id("test.busy").unwrap();
    // First operation enters activation and blocks inside `start`; next 16 fill the queue.
    let _first = coordinator
        .invoke("test.busy", instance, 1, "entry", "action")
        .unwrap();
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();

    for index in 0..16 {
        let _ = coordinator
            .invoke("test.busy", instance, 1, format!("entry-{index}"), "action")
            .unwrap();
    }

    let started = std::time::Instant::now();
    let busy = coordinator
        .invoke("test.busy", instance, 1, "overflow", "action")
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(200));
    assert!(matches!(
        busy,
        crate::OperationError::Host {
            code: crate::OperationErrorCode::OperationPending,
            ..
        }
    ));

    let view_err = coordinator
        .view_event(
            "test.busy",
            instance,
            1,
            "view",
            1,
            nanika_protocol::ViewEvent::Resumed
        )
        .unwrap_err();
    assert!(matches!(
        view_err,
        crate::OperationError::Host {
            code: crate::OperationErrorCode::OperationPending,
            ..
        }
    ));

    let refresh_err = coordinator.refresh("test.busy", 1).unwrap_err();
    assert!(matches!(
        refresh_err,
        crate::OperationError::Host {
            code: crate::OperationErrorCode::OperationPending,
            ..
        }
    ));

    let (config_tx, _config_rx) = mpsc::sync_channel(1);
    let config_err = worker
        .apply_configuration(
            "cfg-overflow".into(),
            Default::default(),
            true,
            Arc::new(|_| {}),
            config_tx
        )
        .unwrap_err();
    assert!(matches!(
        config_err,
        crate::OperationError::Host {
            code: crate::OperationErrorCode::OperationPending,
            ..
        }
    ));

    // Coalescable query and text read still succeed without blocking when the queue is full.
    worker.query(1, "q1");
    worker.query(2, "q2");
    let wake1_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake1_flag = Arc::clone(&wake1_count);
    let (read1_tx, read1_rx) = mpsc::channel();
    worker
        .read_text(crate::ExtensionTextRead {
            request_id: 1,
            generation: 1,
            view_id: "view".into(),
            read: nanika_protocol::TextRead {
                document_id: "doc".into(),
                revision: "1".into(),
                index: 0
            }
            .into(),
            completion: crate::TextReadSender::new(
                read1_tx,
                Some(Arc::new(move || {
                    wake1_flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }))
            )
        })
        .unwrap();
    let wake2_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake2_flag = Arc::clone(&wake2_count);
    let (read2_tx, read2_rx) = mpsc::channel();
    worker
        .read_text(crate::ExtensionTextRead {
            request_id: 2,
            generation: 1,
            view_id: "view".into(),
            read: nanika_protocol::TextRead {
                document_id: "doc".into(),
                revision: "2".into(),
                index: 0
            }
            .into(),
            completion: crate::TextReadSender::new(
                read2_tx,
                Some(Arc::new(move || {
                    wake2_flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }))
            )
        })
        .unwrap();
    assert!(matches!(
        read1_rx.recv_timeout(Duration::from_millis(200)),
        Ok(Err(crate::OperationError::Host {
            code: crate::OperationErrorCode::Cancelled,
            ..
        }))
    ));
    assert_eq!(wake1_count.load(std::sync::atomic::Ordering::SeqCst), 1);

    let _ = release_tx.send(());
    coordinator.shutdown();
    assert!(read2_rx.recv_timeout(Duration::from_secs(1)).is_ok());
    assert_eq!(wake2_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    owner.shutdown();
}

#[test]
fn worker_lifetime_drop_wakes_and_completes_pending_text_read() {
    let state = Arc::new((Mutex::new(ExtensionSearchState::default()), Condvar::new()));
    let wake_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake_flag = Arc::clone(&wake_count);
    let (tx, rx) = mpsc::channel();
    state.0.lock().unwrap().text_read = Some(crate::ExtensionTextRead {
        request_id: 9,
        generation: 1,
        view_id: "view".into(),
        read: nanika_protocol::TextRead {
            document_id: "doc".into(),
            revision: "1".into(),
            index: 0
        }
        .into(),
        completion: crate::TextReadSender::new(
            tx,
            Some(Arc::new(move || {
                wake_flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }))
        )
    });
    drop(crate::ExtensionWorkerLifetime {
        state,
        notifier: Arc::new(Mutex::new(None))
    });
    let error = rx
        .recv_timeout(Duration::from_secs(1))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        error,
        crate::OperationError::new(crate::OperationErrorCode::ExtensionUnavailable)
    );
    assert_eq!(wake_count.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn text_read_sender_wakes_once_after_channel_delivery_and_on_drop() {
    let wake_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake_flag = Arc::clone(&wake_count);
    let (tx, rx) = mpsc::channel();
    let sender = crate::TextReadSender::new(
        tx,
        Some(Arc::new(move || {
            wake_flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }))
    );
    let chunk = nanika_protocol::SourceChunk::Text {
        chunk: nanika_protocol::TextChunk {
            document_id: "doc".into(),
            revision: "1".into(),
            index: 0,
            value: "hello".into()
        }
    };
    sender.send(Ok(chunk.clone()));
    assert_eq!(wake_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap().unwrap(),
        chunk
    );

    let drop_wakes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let drop_flag = Arc::clone(&drop_wakes);
    let (drop_tx, drop_rx) =
        mpsc::channel::<Result<nanika_protocol::SourceChunk, crate::OperationError>>();
    drop(crate::TextReadSender::new(
        drop_tx,
        Some(Arc::new(move || {
            drop_flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }))
    ));
    assert_eq!(drop_wakes.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(matches!(
        drop_rx.recv_timeout(Duration::from_secs(1)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}
