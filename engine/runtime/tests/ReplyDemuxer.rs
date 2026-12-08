use std::sync::{Arc, Mutex, mpsc};

use nanika_protocol::{Message, OperationProgress, TextChunk, TextRead, message};

use super::ReplyDemuxer;

#[test]
fn invalid_progress_preserves_the_accepted_task_and_its_terminal_result() {
    let demuxer = ReplyDemuxer::default();
    let resources = nanika_localization::ResourceSet::new(
        nanika_localization::SupportedLocale::English,
        [(
            nanika_localization::SupportedLocale::English,
            vec![("en.ftl".into(), "scan = Scanning".into())]
        )]
        .into(),
        false
    )
    .unwrap();
    let updates = Arc::new(Mutex::new(Vec::new()));
    let observed = updates.clone();
    let (completed, completion) = mpsc::channel();
    assert!(demuxer.register_configuration(
        "task".into(),
        Arc::new(move |value| observed.lock().unwrap().push(value)),
        Some(Arc::new(resources)),
        Box::new(move |result| completed.send(result).unwrap())
    ));
    for (id, label, count) in [
        ("task", "scan", 1),
        ("foreign", "scan", 2),
        ("task", "missing", 2)
    ] {
        assert!(demuxer.dispatch(&Ok(Some(Message::ConfigurationProgress {
            request_id: id.into(),
            progress: OperationProgress {
                label: message(label, []),
                completed: count,
                total: Some(3)
            }
        }))));
    }
    assert_eq!(
        updates.lock().unwrap().as_slice(),
        &[OperationProgress {
            label: message("scan", []),
            completed: 1,
            total: Some(3)
        }]
    );
    assert!(completion.try_recv().is_err());
    assert!(!demuxer.register_configuration(
        "replacement".into(),
        Arc::new(|_| panic!("not admitted")),
        None,
        Box::new(|result| assert!(result.is_err()))
    ));
    assert!(demuxer.dispatch(&Ok(Some(Message::ConfigurationApplied {
        request_id: "task".into()
    }))));
    completion.recv().unwrap().unwrap();
    assert!(demuxer.dispatch(&Ok(Some(Message::ConfigurationProgress {
        request_id: "task".into(),
        progress: OperationProgress {
            label: message("scan", []),
            completed: 3,
            total: Some(3)
        }
    }))));
    assert_eq!(updates.lock().unwrap().len(), 1);
}

#[test]
fn correlated_configuration_failure_uses_retained_resources() {
    let demuxer = ReplyDemuxer::default();
    let resources = Arc::new(
        nanika_localization::ResourceSet::new(
            nanika_localization::SupportedLocale::English,
            [(
                nanika_localization::SupportedLocale::English,
                vec![("en.ftl".into(), "failed = Could not save".into())]
            )]
            .into(),
            false
        )
        .unwrap()
    );
    let (send, receive) = mpsc::channel();
    assert!(demuxer.register_configuration(
        "save".into(),
        Arc::new(|_| {}),
        Some(resources.clone()),
        Box::new(move |result| send.send(result).unwrap())
    ));
    drop(resources);
    for (id, consumed) in [("other", false), ("save", true)] {
        assert_eq!(
            demuxer.dispatch(&Ok(Some(Message::Error {
                request_id: Some(id.into()),
                error: nanika_protocol::ProtocolError::new("save_failed", message("failed", []))
                    .with_detail("disk full")
            }))),
            consumed
        );
        if !consumed {
            assert!(receive.try_recv().is_err());
        }
    }
    let crate::SupervisorError::Reported(error) = receive.recv().unwrap().unwrap_err() else {
        panic!("typed failure");
    };
    assert_eq!(error.error.code, "save_failed");
    assert_eq!(error.error.detail.as_deref(), Some("disk full"));
    assert!(error.messages.values().all(|text| text == "Could not save"));
    assert!(demuxer.register_configuration(
        "next".into(),
        Arc::new(|_| {}),
        None,
        Box::new(|_| {})
    ));
}

#[test]
fn only_matching_identity_completes_refresh_and_releases_admission() {
    let demuxer = Arc::new(ReplyDemuxer::default());
    let (sender, receiver) = mpsc::channel();
    let next = Arc::clone(&demuxer);
    assert!(demuxer.register_refresh(
        "scan".to_owned(),
        7,
        None,
        Box::new(move |result| {
            sender.send(result).unwrap();
            // Completion runs outside the lock so the next request can register immediately.
            assert!(next.register_refresh("next".to_owned(), 8, None, Box::new(|_| {})));
        })
    ));
    for (id, generation) in [("other", 7), ("scan", 6)] {
        assert!(!demuxer.dispatch(&Ok(Some(Message::Refreshed {
            request_id: id.to_owned(),
            generation
        }))));
        assert!(receiver.try_recv().is_err());
    }
    assert!(!demuxer.dispatch(&Ok(Some(Message::CandidatesChanged))));
    assert!(demuxer.dispatch(&Ok(Some(Message::Refreshed {
        request_id: "scan".to_owned(),
        generation: 7
    }))));
    assert!(receiver.recv().unwrap().is_ok());
}

#[test]
fn eof_fails_all_pending_and_future_requests() {
    let demuxer = ReplyDemuxer::default();
    let (refresh_tx, refresh_rx) = mpsc::channel();
    let (text_tx, text_rx) = mpsc::channel();
    assert!(demuxer.register_refresh(
        "scan".to_owned(),
        1,
        None,
        Box::new(move |result| refresh_tx.send(result).unwrap())
    ));
    assert!(demuxer.register_text_read(
        "text-read-1".into(),
        1,
        TextRead {
            document_id: "doc".into(),
            revision: "1".into(),
            index: 0
        },
        None,
        Box::new(move |result| text_tx.send(result).unwrap())
    ));
    assert!(!demuxer.dispatch(&Ok(None)));
    assert!(refresh_rx.recv().unwrap().is_err());
    assert!(text_rx.recv().unwrap().is_err());

    let (later_refresh_tx, later_refresh_rx) = mpsc::channel();
    assert!(!demuxer.register_refresh(
        "later".to_owned(),
        2,
        None,
        Box::new(move |result| later_refresh_tx.send(result).unwrap())
    ));
    assert!(later_refresh_rx.recv().unwrap().is_err());

    let (later_text_tx, later_text_rx) = mpsc::channel();
    assert!(!demuxer.register_text_read(
        "text-read-closed".into(),
        1,
        TextRead {
            document_id: "doc".into(),
            revision: "1".into(),
            index: 0
        },
        None,
        Box::new(move |result| later_text_tx.send(result).unwrap())
    ));
    assert!(later_text_rx.recv().unwrap().is_err());
}

#[test]
fn refresh_failure_does_not_consume_another_operations_error() {
    let demuxer = ReplyDemuxer::default();
    let (sender, receiver) = mpsc::channel();
    assert!(demuxer.register_refresh(
        "scan".to_owned(),
        1,
        None,
        Box::new(move |result| sender.send(result).unwrap())
    ));
    assert!(!demuxer.dispatch(&Ok(Some(Message::Error {
        request_id: Some("query".to_owned()),
        error: nanika_protocol::ProtocolError::new(
            "query_failed".to_owned(),
            "query error".to_owned()
        )
    }))));
    assert!(receiver.try_recv().is_err());
    assert!(demuxer.dispatch(&Ok(Some(Message::Error {
        request_id: Some("scan".to_owned()),
        error: nanika_protocol::ProtocolError::new(
            "scan_failed".to_owned(),
            "scan error".to_owned()
        )
    }))));
    assert!(
        receiver
            .recv()
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("scan error")
    );
}

#[test]
fn global_failure_completes_all_pending_slots_without_consuming_the_shared_frame() {
    for localized in [true, false] {
        let demuxer = ReplyDemuxer::default();
        let (config_tx, config_rx) = mpsc::channel();
        let (refresh_tx, refresh_rx) = mpsc::channel();
        let (text_tx, text_rx) = mpsc::channel();
        let resources = nanika_localization::ResourceSet::new(
            nanika_localization::SupportedLocale::English,
            [(
                nanika_localization::SupportedLocale::English,
                vec![("en.ftl".into(), "failed = Could not refresh".into())]
            )]
            .into(),
            false
        )
        .unwrap();
        let resources = localized.then(|| Arc::new(resources));
        assert!(demuxer.register_configuration(
            "cfg".into(),
            Arc::new(|_| {}),
            resources.clone(),
            Box::new(move |result| config_tx.send(result).unwrap())
        ));
        assert!(demuxer.register_refresh(
            "scan".into(),
            1,
            resources.clone(),
            Box::new(move |result| refresh_tx.send(result).unwrap())
        ));
        assert!(demuxer.register_text_read(
            "text-read-current".into(),
            2,
            TextRead {
                document_id: "doc".into(),
                revision: "rev".into(),
                index: 0
            },
            resources,
            Box::new(move |result| text_tx.send(result).unwrap())
        ));
        assert!(!demuxer.dispatch(&Ok(Some(Message::Error {
            request_id: None,
            error: nanika_protocol::ProtocolError::new(
                "scan_failed",
                nanika_protocol::message("failed", [])
            )
        }))));
        for failure in [
            config_rx.recv().unwrap().unwrap_err(),
            refresh_rx.recv().unwrap().unwrap_err(),
            text_rx.recv().unwrap().unwrap_err()
        ] {
            if localized {
                let crate::SupervisorError::Reported(error) = failure else {
                    panic!("typed failure");
                };
                assert!(
                    error
                        .messages
                        .values()
                        .all(|text| text == "Could not refresh")
                );
            } else {
                assert!(matches!(
                    failure,
                    crate::SupervisorError::UnexpectedMessage(_)
                ));
            }
        }
        assert!(demuxer.register_refresh("next".into(), 2, None, Box::new(|_| {})));
    }
}

#[test]
fn stale_reads_never_block_or_enter_the_navigation_receiver() {
    let demuxer = ReplyDemuxer::default();
    let read = TextRead {
        document_id: "doc".into(),
        revision: "rev".into(),
        index: 0
    };
    let (send, receive) = mpsc::channel();
    let first = send.clone();
    demuxer.register_text_read(
        "text-read-1".into(),
        1,
        read.clone(),
        None,
        Box::new(move |result| {
            first.send(result).unwrap();
        })
    );
    demuxer.register_text_read(
        "text-read-2".into(),
        2,
        read,
        None,
        Box::new(move |result| {
            send.send(result).unwrap();
        })
    );
    assert!(receive.recv().unwrap().is_err());
    let response = |id: &str, generation| {
        Ok(Some(Message::TextReadResult {
            request_id: id.into(),
            generation,
            chunk: TextChunk {
                document_id: "doc".into(),
                revision: "rev".into(),
                index: 0,
                value: "text".into()
            }
            .into()
        }))
    };
    assert!(demuxer.dispatch(&response("text-read-1", 1)));
    assert!(receive.try_recv().is_err());
    assert!(demuxer.dispatch(&response("text-read-2", 2)));
    let nanika_protocol::SourceChunk::Text { chunk } = receive.recv().unwrap().unwrap() else {
        panic!("wrong source kind")
    };
    assert_eq!(chunk.value, "text");
    assert!(demuxer.dispatch(&response("text-read-2", 2)));
    assert!(!demuxer.dispatch(&Ok(Some(Message::ViewsChanged {
        text: Default::default()
    }))));
}

#[test]
fn text_read_rejects_revision_size_and_generation_mismatch() {
    for (revision, generation, value) in [
        ("old", 1, "text".to_owned()),
        ("rev", 2, "text".to_owned()),
        (
            "rev",
            1,
            "x".repeat(nanika_protocol::DETAIL_TEXT_BATCH_CHARS + 1)
        )
    ] {
        let demuxer = ReplyDemuxer::default();
        let (send, receive) = mpsc::channel();
        demuxer.register_text_read(
            "text-read-1".into(),
            1,
            TextRead {
                document_id: "doc".into(),
                revision: "rev".into(),
                index: 0
            },
            None,
            Box::new(move |result| {
                send.send(result).unwrap();
            })
        );
        assert!(
            demuxer.dispatch(&Ok(Some(Message::TextReadResult {
                request_id: "text-read-1".into(),
                generation,
                chunk: TextChunk {
                    document_id: "doc".into(),
                    revision: revision.into(),
                    index: 0,
                    value
                }
                .into()
            })))
        );
        assert!(receive.recv().unwrap().is_err());
    }
}

#[test]
fn stale_text_read_error_does_not_complete_current_read_and_current_error_is_prepared() {
    let demuxer = ReplyDemuxer::default();
    let (send, receive) = mpsc::channel();
    let resources = nanika_localization::ResourceSet::new(
        nanika_localization::SupportedLocale::English,
        [(
            nanika_localization::SupportedLocale::English,
            vec![("en.ftl".into(), "failed = Could not read document".into())]
        )]
        .into(),
        false
    )
    .unwrap();
    demuxer.register_text_read(
        "text-read-current".into(),
        2,
        TextRead {
            document_id: "doc".into(),
            revision: "rev".into(),
            index: 0
        },
        Some(Arc::new(resources)),
        Box::new(move |result| send.send(result).unwrap())
    );
    for id in ["text-read-old", "text-read-current"] {
        assert!(
            demuxer.dispatch(&Ok(Some(Message::Error {
                request_id: Some(id.into()),
                error: nanika_protocol::ProtocolError::new("read_failed", message("failed", []))
                    .with_detail("source unavailable")
            })))
        );
        if id == "text-read-old" {
            assert!(receive.try_recv().is_err());
        }
    }
    let crate::SupervisorError::Reported(error) = receive.recv().unwrap().unwrap_err() else {
        panic!("typed failure");
    };
    assert_eq!(error.error.detail.as_deref(), Some("source unavailable"));
    assert!(
        error
            .messages
            .values()
            .all(|text| text == "Could not read document")
    );
}

#[test]
fn failing_one_send_slot_does_not_close_other_in_flight_slots() {
    let demuxer = ReplyDemuxer::default();
    let (config_tx, config_rx) = mpsc::channel();
    let (refresh_tx, refresh_rx) = mpsc::channel();
    let (text_tx, text_rx) = mpsc::channel();

    assert!(demuxer.register_configuration(
        "cfg".into(),
        Arc::new(|_| {}),
        None,
        Box::new(move |result| config_tx.send(result).unwrap())
    ));
    assert!(demuxer.register_refresh(
        "ref".into(),
        1,
        None,
        Box::new(move |result| refresh_tx.send(result).unwrap())
    ));
    assert!(demuxer.register_text_read(
        "text".into(),
        1,
        TextRead {
            document_id: "doc".into(),
            revision: "rev".into(),
            index: 0
        },
        None,
        Box::new(move |result| text_tx.send(result).unwrap())
    ));

    demuxer.fail_text_read(crate::SupervisorError::ChannelClosed);
    assert!(matches!(
        text_rx.recv().unwrap(),
        Err(crate::SupervisorError::ChannelClosed)
    ));
    assert!(config_rx.try_recv().is_err());
    assert!(refresh_rx.try_recv().is_err());

    assert!(demuxer.dispatch(&Ok(Some(Message::Refreshed {
        request_id: "ref".into(),
        generation: 1
    }))));
    refresh_rx.recv().unwrap().unwrap();

    demuxer.fail_refresh(crate::SupervisorError::ChannelClosed);
    assert!(refresh_rx.try_recv().is_err());

    assert!(demuxer.dispatch(&Ok(Some(Message::ConfigurationApplied {
        request_id: "cfg".into()
    }))));
    config_rx.recv().unwrap().unwrap();

    // Subsequent configuration send failures settle only that slot without closing the demuxer.
    assert!(demuxer.register_configuration(
        "cfg-2".into(),
        Arc::new(|_| {}),
        None,
        Box::new(|_| {})
    ));
    demuxer.fail_configuration(crate::SupervisorError::ChannelClosed);
    assert!(demuxer.register_text_read(
        "text-2".into(),
        2,
        TextRead {
            document_id: "doc".into(),
            revision: "rev".into(),
            index: 0
        },
        None,
        Box::new(|_| {})
    ));
}
