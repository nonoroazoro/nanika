use super::*;
use crate::codex::open_connection;
use futures_lite::{
    future::{block_on, zip},
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader}
};
use nanika_extension_chat::ProviderPermissionDecision;
use std::{
    os::unix::net::UnixStream,
    sync::{Arc, Mutex}
};

#[test]
fn stop_during_streaming_keeps_text_and_sends_one_interrupt() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (commands, mut input) = mpsc::channel(5);
        let commands = Mutex::new(commands);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            if let SessionEvent::Message {
                message,
                append: true,
                ..
            } = &event
                && message.role == nanika_protocol::ConversationMessageRole::Assistant
            {
                let mut commands = commands.lock().unwrap();
                commands
                    .try_send(SessionCommand::SetConfig {
                        config: "model".into(),
                        value: "model-b".into()
                    })
                    .unwrap();
                commands
                    .try_send(SessionCommand::SetMode {
                        mode: "workspace-write".into()
                    })
                    .unwrap();
                commands
                    .try_send(SessionCommand::Rename {
                        submission: 19,
                        title: "Renamed while running".into()
                    })
                    .unwrap();
                commands.try_send(SessionCommand::Stop).unwrap();
                commands.try_send(SessionCommand::Stop).unwrap();
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let catalog = serde_json::to_vec(&json!({"id":1,"result":{"data":[{"model":"model-a","displayName":"Model A"},{"model":"model-b","displayName":"Model B"}],"nextCursor":null}})).unwrap();
        let mut catalog_wire = catalog;
        catalog_wire.push(b'\n');
        let mut catalog_output = Vec::new();
        let mut catalog_connection = open_connection(
            futures_lite::io::Cursor::new(catalog_wire),
            &mut catalog_output,
            1_048_576.try_into().unwrap()
        );
        selected
            .settings
            .load_models(&mut catalog_connection, &mut 0)
            .await
            .unwrap();
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            17,
            "hello".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            assert_eq!(start["method"], "turn/start");
            assert_eq!(start["params"]["threadId"], "thread-1");
            _write(&mut peer_writer, json!({"method": "turn/started", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            // Deltas may precede the turn/start response. They must remain visible.
            _write(&mut peer_writer, json!({"method": "item/agentMessage/delta", "params": {"threadId": "thread-1", "turnId": "turn-1", "itemId": "message-1", "delta": "Hello 中文"}})).await;
            _write(&mut peer_writer, json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            let rename = _read(&mut peer_reader).await;
            assert_eq!(rename["method"], "thread/name/set");
            assert_eq!(rename["params"]["threadId"], "thread-1");
            _write(&mut peer_writer, json!({"id": rename["id"], "result": {}})).await;
            let stop = _read(&mut peer_reader).await;
            assert_eq!(stop["method"], "turn/interrupt");
            assert_eq!(stop["params"]["turnId"], "turn-1");
            _write(&mut peer_writer, json!({"id": stop["id"], "result": {}})).await;
            _write(&mut peer_writer, json!({"method": "item/completed", "params": {"threadId": "thread-1", "turnId": "turn-1", "item": {"type": "agentMessage", "id": "message-1", "text": "Hello 中文"}}})).await;
            _write(&mut peer_writer, json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})).await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("streaming or Stop stopped making progress")
        })
        .await;
        result.unwrap();
        assert_eq!(request, 3);
        assert_eq!(
            selected.settings.turn_params("thread-1", "next".into())["model"],
            "model-b"
        );
        assert!(
            !observed
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, SessionEvent::Failed { .. }))
        );
        let observed = observed.lock().unwrap();
        let mut text = String::new();
        for event in observed.iter() {
            if let SessionEvent::Message {
                message, append, ..
            } = event
                && message.role == nanika_protocol::ConversationMessageRole::Assistant
            {
                if !append {
                    text.clear();
                }
                text.push_str(&message.text);
            }
        }
        assert_eq!(text, "Hello 中文");
        assert!(observed.iter().any(|event| matches!(event, SessionEvent::Finished { submission: 17, result: Ok(response) } if *response == ProviderTurnOutcome::Cancelled)));
    });
}

#[test]
fn native_permission_retains_details_choices_and_response_authority() {
    block_on(async {
        let (sender, mut receiver) = mpsc::channel(8);
        let params = json!({"threadId": "thread-1", "turnId": "turn-1", "itemId": "command-1", "command": "echo hello", "cwd": "/tmp", "reason": "Requested command", "proposedExecpolicyAmendment": ["echo"]});
        let (request, responder, options) = super::super::approval::request(
            "thread-1",
            "item/commandExecution/requestApproval",
            params.clone(),
            json!("approval-1"),
            sender
        )
        .unwrap();
        assert_eq!(request.input, params);
        assert_eq!(
            options.description,
            nanika_protocol::message("permission-command", [("provider".into(), "Codex".into())])
        );
        assert_eq!(options.labels.len(), options.responses.len());
        assert_eq!(
            options.labels[0],
            nanika_protocol::message("permission-allow-once", [])
        );
        assert_eq!(
            options.labels[1],
            nanika_protocol::message("permission-command-session", [])
        );
        assert_eq!(
            options.labels[4],
            nanika_protocol::message("permission-save-command", [])
        );
        assert_eq!(options.responses[0], json!({"decision": "accept"}));
        assert_eq!(
            options.responses[1],
            json!({"decision": "acceptForSession"})
        );
        assert!(request.options[1].name.contains("session"));
        assert_eq!(
            options.responses[4],
            json!({"decision": {"acceptWithExecpolicyAmendment": {"execpolicy_amendment": ["echo"]}}})
        );
        responder
            .respond(ProviderPermissionDecision::Selected("0".into()))
            .unwrap();
        let (id, response) = receiver.next().await.unwrap();
        assert_eq!(id, "approval-1");
        assert!(
            matches!(response.unwrap(), ProviderPermissionDecision::Selected(selected) if selected == "0")
        );
    });
}

#[test]
fn missing_turn_identity_never_publishes_or_completes_the_current_reply() {
    for (method, params) in [
        (
            "item/agentMessage/delta",
            json!({"itemId":"reply", "delta":"unscoped"})
        ),
        (
            "item/started",
            json!({"item":{"id":"tool", "type":"commandExecution"}})
        ),
        (
            "item/completed",
            json!({"item":{"id":"reply", "type":"agentMessage", "text":"unscoped"}})
        ),
        ("turn/started", json!({"turn":{"status":"inProgress"}})),
        ("turn/completed", json!({"turn":{"status":"completed"}}))
    ] {
        let mut params = params;
        params["threadId"] = json!("thread-1");
        let (result, events) =
            _replay_notifications(vec![json!({"method":method, "params":params})]);
        assert!(result.is_err(), "{method} accepted a missing turn identity");
        assert!(events.iter().all(|event| matches!(event, SessionEvent::Resumable { locator } if locator.session_id == "thread-1")), "{method} changed the current reply");
    }
}

#[test]
fn foreign_and_stale_notifications_do_not_mutate_the_active_reply() {
    let (result, events) = _replay_notifications(vec![
        json!({"method":"item/agentMessage/delta", "params":{"threadId":"other-thread","turnId":"turn-1","itemId":"foreign","delta":"foreign"}}),
        json!({"method":"item/agentMessage/delta", "params":{"threadId":"thread-1","turnId":"old-turn","itemId":"stale","delta":"stale"}}),
        json!({"method":"turn/completed", "params":{"threadId":"thread-1","turn":{"id":"old-turn","status":"completed"}}}),
        json!({"method":"item/agentMessage/delta", "params":{"threadId":"thread-1","turnId":"turn-1","itemId":"reply","delta":"current"}}),
        json!({"method":"turn/completed", "params":{"threadId":"thread-1","turn":{"id":"turn-1","status":"completed"}}}),
    ]);
    result.unwrap();
    assert_eq!(events.len(), 4);
    assert!(
        matches!(&events[0], SessionEvent::Resumable { locator } if locator.session_id == "thread-1")
    );
    let SessionEvent::Message { message, .. } = &events[1] else {
        panic!("missing current text")
    };
    assert_eq!(message.text, "current");
    assert!(matches!(
        &events[3],
        SessionEvent::Finished {
            submission: 1,
            result: Ok(_)
        }
    ));
}

fn _replay_notifications(notifications: Vec<Value>) -> (io::Result<()>, Vec<SessionEvent>) {
    block_on(async {
        let mut frames =
            vec![json!({"id":1,"result":{"turn":{"id":"turn-1","status":"inProgress"}}})];
        frames.extend(notifications);
        let wire = frames
            .into_iter()
            .map(|frame| format!("{frame}\n"))
            .collect::<String>();
        let mut connection = open_connection(
            futures_lite::io::Cursor::new(wire),
            Vec::new(),
            4096.try_into().unwrap()
        );
        let (_sender, mut input) = mpsc::channel(2);
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let events = Mutex::new(Vec::new());
        let result = run(
            &mut connection,
            &mut 0,
            &mut input,
            &mut selected,
            1,
            "hello".into(),
            &|event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        )
        .await;
        (result, events.into_inner().unwrap())
    })
}

async fn _read(reader: &mut (impl futures_lite::io::AsyncBufRead + Unpin)) -> Value {
    let mut line = String::new();
    assert!(reader.read_line(&mut line).await.unwrap() > 0);
    serde_json::from_str(&line).unwrap()
}

async fn _write(writer: &mut (impl AsyncWrite + Unpin), value: Value) {
    let mut bytes = serde_json::to_vec(&value).unwrap();
    bytes.push(b'\n');
    writer.write_all(&bytes).await.unwrap();
    writer.flush().await.unwrap();
}

fn _settings(
    locator: &crate::session::SessionLocator
) -> super::super::codex_settings::CodexSettings {
    super::super::codex_settings::CodexSettings::new(json!({"thread":{"id":locator.session_id},"cwd":locator.directory,"model":"model-a","modelProvider":"openai","sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user"})).unwrap()
}

#[test]
fn streaming_submission_uses_native_steer_with_current_thread_and_turn() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (commands, mut input) = mpsc::channel(2);
        let commands = Mutex::new(commands);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            if let SessionEvent::Message {
                message,
                append: true,
                ..
            } = &event
                && message.role == nanika_protocol::ConversationMessageRole::Assistant
            {
                let mut commands = commands.lock().unwrap();
                commands
                    .try_send(SessionCommand::Prompt {
                        submission: 2,
                        text: "follow up".into()
                    })
                    .unwrap();
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            17,
            "hello".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            assert_eq!(start["method"], "turn/start");
            assert_eq!(start["params"]["threadId"], "thread-1");
            _write(&mut peer_writer, json!({"method": "turn/started", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            // Deltas may precede the turn/start response. They must remain visible.
            _write(&mut peer_writer, json!({"method": "item/agentMessage/delta", "params": {"threadId": "thread-1", "turnId": "turn-1", "itemId": "message-1", "delta": "Hello 中文"}})).await;
            _write(&mut peer_writer, json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            let stop = _read(&mut peer_reader).await;
            assert_eq!(stop["method"], "turn/steer");
            assert_eq!(stop["params"]["threadId"], "thread-1");
            assert_eq!(stop["params"]["input"][0]["text"], "follow up");
            assert_eq!(stop["params"]["expectedTurnId"], "turn-1");
            _write(&mut peer_writer, json!({"id": stop["id"], "result": {}})).await;
            _write(&mut peer_writer, json!({"method": "item/completed", "params": {"threadId": "thread-1", "turnId": "turn-1", "item": {"type": "agentMessage", "id": "message-1", "text": "Hello 中文"}}})).await;
            _write(&mut peer_writer, json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})).await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("streaming or Stop stopped making progress")
        })
        .await;
        result.unwrap();
        assert!(observed.lock().unwrap().iter().any(|event| matches!(
            event,
            SessionEvent::Steered {
                submission: 2,
                result: Ok(())
            }
        )));
    });
}

#[test]
fn steering_waits_for_bound_turn_id_and_rejects_invalid_input() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(4);
        // Send both an invalid empty steer and a valid steer BEFORE turn/started or turn/start reply arrives.
        commands
            .try_send(SessionCommand::Prompt {
                submission: 2,
                text: "   ".into()
            })
            .unwrap();
        commands
            .try_send(SessionCommand::Prompt {
                submission: 3,
                text: "queued follow up".into()
            })
            .unwrap();
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "hello".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            assert_eq!(start["method"], "turn/start");
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "bound-turn-1", "status": "inProgress", "items": []}}})
            )
            .await;
            let steer = _read(&mut peer_reader).await;
            assert_eq!(steer["method"], "turn/steer");
            assert_eq!(steer["params"]["expectedTurnId"], "bound-turn-1");
            assert_eq!(steer["params"]["input"][0]["text"], "queued follow up");
            _write(&mut peer_writer, json!({"id": steer["id"], "result": {}})).await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "bound-turn-1", "status": "completed", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("queued steer did not complete")
        })
        .await;
        result.unwrap();
        let recorded = observed.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Steered {
                submission: 2,
                result: Err(_)
            }
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Steered {
                submission: 3,
                result: Ok(())
            }
        )));
    });
}

#[test]
fn steer_rejected_by_turn_completion_race_recovers_as_deferred_turn() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(4);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;

            commands
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "race follow up".into()
                })
                .unwrap();
            let steer = _read(&mut peer_reader).await;
            assert_eq!(steer["method"], "turn/steer");
            _write(
                &mut peer_writer,
                json!({
                    "id": steer["id"],
                    "error": {"code": -32000, "message": "expectedTurnId turn-1 is no longer active"}
                })
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "completed", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex steer race recovery check timed out")
        })
        .await;
        result.unwrap();
        assert_eq!(selected.pending_prompts.len(), 1);
        let (queued_sub, queued_prompt) = selected.pending_prompts.pop_front().unwrap();
        assert_eq!(queued_sub, 2);
        assert_eq!(queued_prompt.text(), "race follow up");
        assert!(
            !observed
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, SessionEvent::Steered { result: Err(_), .. }))
        );
    });
}

#[test]
fn stop_cancels_pre_stop_pending_and_deferred_prompts_but_keeps_post_stop() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(8);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let (steered_tx, steered_rx) = futures_channel::oneshot::channel();
        let steered_sig = Mutex::new(Some(steered_tx));
        let (barrier_tx, barrier_rx) = futures_channel::oneshot::channel();
        let barrier_sig = Mutex::new(Some(barrier_tx));
        let events = |event| {
            match &event {
                SessionEvent::Message { .. } => {
                    if let Some(tx) = steered_sig.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }
                SessionEvent::Configured { .. } => {
                    if let Some(tx) = barrier_sig.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }
                _ => {}
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;

            commands
                .try_send(SessionCommand::Prompt {
                    submission: 11,
                    text: "steer before stop".into()
                })
                .unwrap();
            let steer = _read(&mut peer_reader).await;
            assert_eq!(steer["method"], "turn/steer");
            _write(
                &mut peer_writer,
                json!({
                    "id": steer["id"],
                    "error": {"code": -32000, "message": "expectedTurnId turn-1 is no longer active"}
                })
            )
            .await;
            _write(
                &mut peer_writer,
                json!({
                    "method": "item/agentMessage/delta",
                    "params": {"threadId": "thread-1", "turnId": "turn-1", "itemId": "message-barrier", "delta": "."}
                })
            )
            .await;
            let _ = steered_rx.await;

            commands.try_send(SessionCommand::Stop).unwrap();
            let interrupt = _read(&mut peer_reader).await;
            assert_eq!(interrupt["method"], "turn/interrupt");
            commands
                .try_send(SessionCommand::Prompt {
                    submission: 12,
                    text: "queued after stop".into()
                })
                .unwrap();
            commands
                .try_send(SessionCommand::SetMode {
                    mode: "workspace-write".into()
                })
                .unwrap();
            let _ = barrier_rx.await;
            _write(
                &mut peer_writer,
                json!({"id": interrupt["id"], "result": {}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex stop pre/post prompt test timed out")
        })
        .await;
        result.unwrap();
        assert_eq!(selected.pending_prompts.len(), 1);
        let (queued_sub, queued_prompt) = selected.pending_prompts.pop_front().unwrap();
        assert_eq!(queued_sub, 12);
        assert_eq!(queued_prompt.text(), "queued after stop");
        let recorded = observed.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 11,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
    });
}

#[test]
fn started_at_from_turn_started_survives_turn_completed_without_timestamp() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (_commands, mut input) = mpsc::channel(2);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "hello".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": [], "startedAt": 1_700_000_000}}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({
                    "method": "turn/started",
                    "params": {
                        "threadId": "thread-1",
                        "turn": {"id": "turn-1", "status": "inProgress", "items": []}
                    }
                })
            )
            .await;
            _write(
                &mut peer_writer,
                json!({
                    "method": "item/completed",
                    "params": {
                        "threadId": "thread-1",
                        "turnId": "turn-1",
                        "item": {"id": "msg-1", "type": "agentMessage", "text": "done"}
                    }
                })
            )
            .await;
            _write(
                &mut peer_writer,
                json!({
                    "method": "turn/completed",
                    "params": {
                        "threadId": "thread-1",
                        "turn": {"id": "turn-1", "status": "completed", "items": [], "durationMs": 4200}
                    }
                })
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex started_at preservation test timed out")
        })
        .await;
        result.unwrap();
        let recorded = observed.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. }
                if message.id == "msg-1" && message.timestamp == Some(1_700_000_000)
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::TurnTiming {
                duration_ms: Some(4200),
                ..
            }
        )));
    });
}

#[test]
fn interrupt_error_resets_stopping_and_permission_during_stopping_auto_cancels() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(4);
        let (stop_failed_tx, stop_failed_rx) = futures_channel::oneshot::channel();
        let stop_failed_tx = Mutex::new(Some(stop_failed_tx));
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            if matches!(
                event,
                SessionEvent::Failed {
                    operation: "stop",
                    ..
                }
            ) && let Some(tx) = stop_failed_tx.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;

            commands.try_send(SessionCommand::Stop).unwrap();
            let first_interrupt = _read(&mut peer_reader).await;
            assert_eq!(first_interrupt["method"], "turn/interrupt");

            _write(
                &mut peer_writer,
                json!({
                    "id": "perm-during-stop",
                    "method": "item/commandExecution/requestApproval",
                    "params": {"threadId": "thread-1", "turnId": "turn-1", "itemId": "cmd-1", "command": "ls"}
                })
            )
            .await;
            let perm_reply = _read(&mut peer_reader).await;
            assert_eq!(perm_reply["id"], "perm-during-stop");
            assert_eq!(perm_reply["result"]["decision"], "cancel");

            _write(
                &mut peer_writer,
                json!({"id": first_interrupt["id"], "error": {"code": -32000, "message": "interrupt failed"}})
            )
            .await;
            stop_failed_rx.await.unwrap();
            commands.try_send(SessionCommand::Stop).unwrap();
            let second_interrupt = _read(&mut peer_reader).await;
            assert_eq!(second_interrupt["method"], "turn/interrupt");
            _write(
                &mut peer_writer,
                json!({"id": second_interrupt["id"], "result": {}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex interrupt retry test timed out")
        })
        .await;
        result.unwrap();
        let recorded = observed.lock().unwrap();
        assert!(
            !recorded
                .iter()
                .any(|event| matches!(event, SessionEvent::Permission { .. }))
        );
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Failed {
                operation: "stop",
                ..
            }
        )));
    });
}

#[test]
fn stop_cancels_pending_permission_and_emits_permission_resolved() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(4);
        let (perm_tx, perm_rx) = futures_channel::oneshot::channel();
        let perm_tx = Mutex::new(Some(perm_tx));
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            if let SessionEvent::Permission { native_id, .. } = &event
                && let Some(tx) = perm_tx.lock().unwrap().take()
            {
                let _ = tx.send(native_id.clone());
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({
                    "id": "perm-before-stop",
                    "method": "item/commandExecution/requestApproval",
                    "params": {"threadId": "thread-1", "turnId": "turn-1", "itemId": "cmd-1", "command": "ls"}
                })
            )
            .await;
            let emitted_native_id = perm_rx.await.unwrap();
            commands.try_send(SessionCommand::Stop).unwrap();

            let mut interrupt_id = None;
            let mut saw_perm_cancel = false;
            for _ in 0..2 {
                let frame = _read(&mut peer_reader).await;
                if frame.get("method").and_then(Value::as_str) == Some("turn/interrupt") {
                    interrupt_id = Some(frame["id"].clone());
                } else if frame.get("id").and_then(Value::as_str) == Some("perm-before-stop") {
                    assert_eq!(frame["result"]["decision"], "cancel");
                    saw_perm_cancel = true;
                }
            }
            assert!(saw_perm_cancel);
            let interrupt_id = interrupt_id.expect("turn/interrupt request");
            _write(&mut peer_writer, json!({"id": interrupt_id, "result": {}})).await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})
            )
            .await;
            emitted_native_id
        };
        let (result, emitted_native_id) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex stop pending permission test timed out")
        })
        .await;
        result.unwrap();
        let recorded = observed.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::PermissionResolved { native_id } if native_id == &emitted_native_id
        )));
    });
}

#[test]
fn queued_prompt_never_skips_ahead_of_pending_prompt() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(4);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let (barrier_tx, barrier_rx) = futures_channel::oneshot::channel();
        let barrier = Mutex::new(Some(barrier_tx));
        let events = |event| {
            if matches!(event, SessionEvent::Configured { .. })
                && let Some(tx) = barrier.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut pending_prompts = crate::PendingPromptQueue::new();
        pending_prompts.insert_ordered(10, "pending initial".into());
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            assert_eq!(start["method"], "turn/start");
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;
            commands
                .try_send(SessionCommand::Prompt {
                    submission: 11,
                    text: "newer prompt".into()
                })
                .unwrap();
            commands
                .try_send(SessionCommand::SetMode {
                    mode: "workspace-write".into()
                })
                .unwrap();
            let _ = barrier_rx.await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "completed", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex queue FIFO test timed out")
        })
        .await;
        result.unwrap();
        assert_eq!(selected.pending_prompts.len(), 2);
        let (first_sub, first_prompt) = selected.pending_prompts.pop_front().unwrap();
        let (second_sub, second_prompt) = selected.pending_prompts.pop_front().unwrap();
        assert_eq!(first_sub, 10);
        assert_eq!(first_prompt.text(), "pending initial");
        assert_eq!(second_sub, 11);
        assert_eq!(second_prompt.text(), "newer prompt");
        assert!(
            !observed
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, SessionEvent::Steered { .. }))
        );
    });
}

#[test]
fn second_stop_during_stopping_cancels_post_stop_pending_prompts() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(8);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let (barrier_tx, barrier_rx) = futures_channel::oneshot::channel();
        let barrier = Mutex::new(Some(barrier_tx));
        let events = |event| {
            if matches!(event, SessionEvent::Configured { .. })
                && let Some(tx) = barrier.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;
            commands.try_send(SessionCommand::Stop).unwrap();
            let interrupt = _read(&mut peer_reader).await;
            assert_eq!(interrupt["method"], "turn/interrupt");
            commands
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "queued while stopping".into()
                })
                .unwrap();
            commands.try_send(SessionCommand::Stop).unwrap();
            commands
                .try_send(SessionCommand::SetMode {
                    mode: "workspace-write".into()
                })
                .unwrap();
            let _ = barrier_rx.await;
            _write(
                &mut peer_writer,
                json!({"id": interrupt["id"], "result": {}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex second stop test timed out")
        })
        .await;
        result.unwrap();
        assert!(selected.pending_prompts.is_empty());
        let recorded = observed.lock().unwrap();
        for sub in [1u32, 2] {
            assert!(recorded.iter().any(|event| matches!(
                event,
                SessionEvent::Finished {
                    submission,
                    result: Ok(ProviderTurnOutcome::Cancelled)
                } if *submission == sub
            )));
        }
    });
}

#[test]
fn stopping_steer_error_with_interrupted_or_completed_settles_cancelled() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (mut commands, mut input) = mpsc::channel(8);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let events = |event| {
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-1".into(),
            directory: std::env::temp_dir()
        };
        let mut selected = CodexSession {
            settings: _settings(&locator),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "first".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(
                &mut peer_writer,
                json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})
            )
            .await;
            commands
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "steer racing stop".into()
                })
                .unwrap();
            let steer = _read(&mut peer_reader).await;
            assert_eq!(steer["method"], "turn/steer");
            commands.try_send(SessionCommand::Stop).unwrap();
            let interrupt = _read(&mut peer_reader).await;
            assert_eq!(interrupt["method"], "turn/interrupt");
            _write(
                &mut peer_writer,
                json!({"id": interrupt["id"], "result": {}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"method": "turn/completed", "params": {"threadId": "thread-1", "turn": {"id": "turn-1", "status": "interrupted", "items": []}}})
            )
            .await;
            _write(
                &mut peer_writer,
                json!({"id": steer["id"], "error": {"code": -32000, "message": "Turn interrupted before steer applied"}})
            )
            .await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex steer interrupted test timed out")
        })
        .await;
        result.unwrap();
        let recorded = observed.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 2,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
        assert!(!recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Steered {
                submission: 2,
                result: Err(_)
            }
        )));
    });
}

#[test]
fn server_model_switch_reconciles_stale_effort_and_preserves_mid_turn_mode() {
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (commands, mut input) = mpsc::channel(8);
        let commands = Mutex::new(commands);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&observed);
        let (staged_tx, staged_rx) = futures_channel::oneshot::channel();
        let staged_sig = Mutex::new(Some(staged_tx));
        let (reconciled_tx, reconciled_rx) = futures_channel::oneshot::channel();
        let reconciled_sig = Mutex::new(Some(reconciled_tx));
        let stage = Mutex::new(0u8);
        let configured_count = Mutex::new(0u8);
        let events = |event| {
            match &event {
                SessionEvent::Message {
                    message,
                    append: true,
                    ..
                } if message.role == nanika_protocol::ConversationMessageRole::Assistant
                    && *stage.lock().unwrap() == 0 =>
                {
                    *stage.lock().unwrap() = 1;
                    let mut tx = commands.lock().unwrap();
                    tx.try_send(SessionCommand::SetConfig {
                        config: "effort".into(),
                        value: "high".into()
                    })
                    .unwrap();
                    tx.try_send(SessionCommand::SetMode {
                        mode: "workspace-write".into()
                    })
                    .unwrap();
                }
                SessionEvent::Configured { modes, .. } => {
                    let mut count = configured_count.lock().unwrap();
                    *count += 1;
                    if *count == 2
                        && let Some(tx) = staged_sig.lock().unwrap().take()
                    {
                        let _ = tx.send(());
                    } else if *count >= 3
                        && modes
                            .as_ref()
                            .is_some_and(|m| m.current_mode_id == "danger-full-access")
                        && let Some(tx) = reconciled_sig.lock().unwrap().take()
                    {
                        let _ = tx.send(());
                    }
                }
                _ => {}
            }
            collected.lock().unwrap().push(event);
            Ok(())
        };
        let locator = crate::session::SessionLocator {
            session_id: "thread-reconcile".into(),
            directory: std::env::temp_dir()
        };
        let snapshot = json!({"thread":{"id":"thread-reconcile"},"cwd":std::env::temp_dir(),"model":"model-a","modelProvider":"openai","approvalPolicy":"never","approvalsReviewer":"user","reasoningEffort":"low","sandbox":{"type":"dangerFullAccess"}});
        let mut selected = CodexSession {
            settings: crate::codex::codex_settings::CodexSettings::new(snapshot).unwrap(),
            locator,
            pending_prompts: crate::PendingPromptQueue::new()
        };
        let catalog = serde_json::to_vec(&json!({
            "id": 1,
            "result": {
                "data": [
                    {"model":"model-a","displayName":"Model A","defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}]},
                    {"model":"model-b","displayName":"Model B","defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"minimal"},{"reasoningEffort":"low"}]}
                ],
                "nextCursor": null
            }
        }))
        .unwrap();
        let mut catalog_wire = catalog;
        catalog_wire.push(b'\n');
        let mut catalog_output = Vec::new();
        let mut catalog_connection = open_connection(
            futures_lite::io::Cursor::new(catalog_wire),
            &mut catalog_output,
            1_048_576.try_into().unwrap()
        );
        selected
            .settings
            .load_models(&mut catalog_connection, &mut 0)
            .await
            .unwrap();
        let mut request = 0;
        let task = run(
            &mut connection,
            &mut request,
            &mut input,
            &mut selected,
            1,
            "hello".into(),
            &events
        );
        let server = async {
            let start = _read(&mut peer_reader).await;
            _write(&mut peer_writer, json!({"method": "turn/started", "params": {"threadId": "thread-reconcile", "turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            _write(&mut peer_writer, json!({"method": "item/agentMessage/delta", "params": {"threadId": "thread-reconcile", "turnId": "turn-1", "itemId": "message-1", "delta": "Working"}})).await;
            _write(&mut peer_writer, json!({"id": start["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress", "items": []}}})).await;
            let _ = staged_rx.await;
            _write(
                &mut peer_writer,
                json!({
                    "method": "thread/settings/updated",
                    "params": {
                        "threadId": "thread-reconcile",
                        "threadSettings": {
                            "cwd": std::env::temp_dir(),
                            "model": "model-b",
                            "modelProvider": "openai",
                            "approvalPolicy": "on-request",
                            "reasoningEffort": "low",
                            "sandboxPolicy": {"type":"readOnly","networkAccess":false}
                        }
                    }
                })
            )
            .await;
            commands
                .lock()
                .unwrap()
                .try_send(SessionCommand::SetMode {
                    mode: "danger-full-access".into()
                })
                .unwrap();
            let _ = reconciled_rx.await;
            _write(&mut peer_writer, json!({"method": "item/completed", "params": {"threadId": "thread-reconcile", "turnId": "turn-1", "item": {"type": "agentMessage", "id": "message-1", "text": "Working"}}})).await;
            _write(&mut peer_writer, json!({"method": "turn/completed", "params": {"threadId": "thread-reconcile", "turn": {"id": "turn-1", "status": "completed", "items": []}}})).await;
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex reconcile test timed out");
        })
        .await;
        result.unwrap();
        assert!(
            !observed
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, SessionEvent::Failed { .. })),
            "reconciled stale mid-turn effort must not poison subsequent SetMode or commit"
        );
        let params = selected
            .settings
            .turn_params("thread-reconcile", "next".into());
        assert_eq!(params["approvalPolicy"], "never");
        assert_eq!(params["sandboxPolicy"]["type"], "dangerFullAccess");
    });
}
