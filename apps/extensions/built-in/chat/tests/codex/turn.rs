use super::*;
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
        let mut connection = CodexConnection::new(reader, writer, 1_048_576.try_into().unwrap());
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
                    .try_send(SessionCommand::SetModel {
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
            locator
        };
        let catalog = serde_json::to_vec(&json!({"id":1,"result":{"data":[{"model":"model-a","displayName":"Model A"},{"model":"model-b","displayName":"Model B"}],"nextCursor":null}})).unwrap();
        let mut catalog_wire = catalog;
        catalog_wire.push(b'\n');
        let mut catalog_output = Vec::new();
        let mut catalog_connection = CodexConnection::new(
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
        assert_eq!(options.description_key, "permission-command");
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
        let mut connection = CodexConnection::new(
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
            locator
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
        let mut connection = CodexConnection::new(reader, writer, 1_048_576.try_into().unwrap());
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
            locator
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
fn item_notification_envelope_retains_native_time() {
    let (result, events) = _replay_notifications(vec![
        json!({"method":"item/completed", "params":{"threadId":"thread-1","turnId":"turn-1","completedAtMs":1700000002123_i64,"item":{"id":"reply","type":"agentMessage","text":"Timed reply"}}}),
        json!({"method":"turn/completed", "params":{"threadId":"thread-1","turn":{"id":"turn-1","status":"completed"}}}),
    ]);
    result.unwrap();
    let message = events
        .iter()
        .find_map(|event| match event {
            SessionEvent::Message { message, .. } => Some(message),
            _ => None
        })
        .unwrap();
    assert_eq!(message.timestamp, Some(1700000002));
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
        let mut connection = CodexConnection::new(reader, writer, 1_048_576.try_into().unwrap());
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
            locator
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
