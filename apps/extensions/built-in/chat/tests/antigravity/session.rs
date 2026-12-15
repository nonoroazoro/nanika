use super::*;
use crate::test_duplex::{duplex_pair, read_frame as _read_frame, write_frame as _write_frame};
use crate::{ProviderPermissionDecision, ProviderToolStatus};
use futures_channel::oneshot;
use futures_lite::{
    future::{block_on, zip},
    io::BufReader
};
use nanika_protocol::ConversationMessageRole;
use std::{sync::Mutex, time::Duration};

#[test]
fn unused_draft_closes_native_session_on_shutdown() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (_sender, commands) = futures_channel::mpsc::channel(4);
        let (close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            directory.clone(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            assert_eq!(init["method"], "initialize");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            assert_eq!(new_sess["method"], "session/new");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "draft-1",
                        "update": {
                            "sessionUpdate": "available_commands_update",
                            "availableCommands": [{"name": "explain"}]
                        }
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": new_sess["id"],
                    "result": {
                        "sessionId": "draft-1",
                        "configOptions": [{
                            "id": "model",
                            "category": "model",
                            "type": "select",
                            "currentValue": "gemini-4-neon",
                            "options": [
                                {"value": "gemini-4-neon", "name": "Gemini 4 Neon"},
                                {"value": "claude-opus-5-5", "name": "Claude Opus 5.5"}
                            ]
                        }],
                        "modes": {
                            "currentModeId": "default",
                            "availableModes": [
                                {"id": "default", "name": "Default"},
                                {"id": "plan", "name": "Plan"}
                            ]
                        }
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::DraftConfigured { .. }))
                {
                    break;
                }
            }

            close_tx.send(()).unwrap();
            let closed = _read_frame(&mut peer_reader).await;
            assert_eq!(closed["method"], "session/close");
            assert_eq!(closed["params"]["sessionId"], "draft-1");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":closed["id"],"result":{}})
            )
            .await;
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::DraftConfigured { config, modes: Some(modes), .. }
                if config.iter().any(|c| c.id == "model" && c.current_value == "gemini-4-neon")
                    && modes.current_mode_id == "default"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Commands(cmds) if cmds == &vec!["/explain".to_owned()]
        )));
        assert!(
            !recorded
                .iter()
                .any(|event| matches!(event, SessionEvent::Created(..)))
        );
    });
}

#[test]
fn loads_session_promotes_draft_streams_tools_permissions_and_cancels() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            directory.clone(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": new_sess["id"],
                    "result": {
                        "sessionId": "acp-live-1",
                        "configOptions": [{
                            "id": "model",
                            "category": "model",
                            "type": "select",
                            "currentValue": "gemini-4-neon",
                            "options": [
                                {"value": "gemini-4-neon", "name": "Gemini 4 Neon"},
                                {"value": "claude-opus-5-5", "name": "Claude Opus 5.5"}
                            ]
                        }],
                        "modes": {
                            "currentModeId": "default",
                            "availableModes": [
                                {"id": "default", "name": "Default"},
                                {"id": "plan", "name": "Plan"}
                            ]
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "claude-opus-5-5".into()
                })
                .unwrap();
            let set_opt = _read_frame(&mut peer_reader).await;
            assert_eq!(set_opt["method"], "session/set_config_option");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_opt["id"],
                    "result": {
                        "configOptions": [{
                            "id": "model",
                            "category": "model",
                            "type": "select",
                            "currentValue": "claude-opus-5-5",
                            "options": [
                                {"value": "gemini-4-neon", "name": "Gemini 4 Neon"},
                                {"value": "claude-opus-5-5", "name": "Claude Opus 5.5"}
                            ]
                        }]
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetMode {
                    mode: "plan".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            assert_eq!(set_mode["method"], "session/set_mode");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":set_mode["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Check files".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt["method"], "session/prompt");

            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-live-1",
                        "update": {"sessionUpdate":"agent_thought_chunk","content":{"text":"Plan..."}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-live-1",
                        "update": {"sessionUpdate":"tool_call","toolCallId":"tc-1","kind":"execute","status":"in_progress","name":"run_command","args":{"command":"ls"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": "perm-acp-1",
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "acp-live-1",
                        "toolCall": {"kind":"execute","name":"run_command","args":{"command":"ls"}},
                        "options": [
                            {"optionId":"allow-once","name":"Allow once","kind":"allow_once"},
                            {"optionId":"reject-once","name":"Deny","kind":"reject_once"}
                        ]
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let responder = {
                    let mut guard = events.lock().unwrap();
                    guard.iter_mut().find_map(|event| {
                        if let SessionEvent::Permission { native_id, .. } = event
                            && native_id == "str:perm-acp-1"
                        {
                            let owned =
                                std::mem::replace(event, SessionEvent::Commands(Vec::new()));
                            if let SessionEvent::Permission { responder, .. } = owned {
                                return Some(responder);
                            }
                        }
                        None
                    })
                };
                if let Some(responder) = responder {
                    responder
                        .respond(ProviderPermissionDecision::Selected("allow-once".into()))
                        .unwrap();
                    break;
                }
            }
            let perm_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(perm_reply["result"]["outcome"]["optionId"], "allow-once");

            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-live-1",
                        "update": {"sessionUpdate":"tool_call_update","toolCallId":"tc-1","status":"completed","content":[{"text":"Cargo.toml"}]}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-live-1",
                        "update": {"sessionUpdate":"agent_message_chunk","content":{"text":"Done."}}
                    }
                })
            )
            .await;

            sender.try_send(SessionCommand::Stop).unwrap();
            let cancel = _read_frame(&mut peer_reader).await;
            assert_eq!(cancel["method"], "session/cancel");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": prompt["id"],
                    "result": {"stopReason": "cancelled"}
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Created(snap, _, _) if snap.session_id == "acp-live-1"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. }
                if message.role == ConversationMessageRole::Tool
                    && message.activity
                    && message.text == "Plan..."
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.id == "acp-tool-tc-1" && message.status == Some(ProviderToolStatus::Completed)
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.role == ConversationMessageRole::Assistant && message.text == "Done."
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 1,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
    });
}

#[test]
fn restore_replays_history_chunks_and_tool_calls_before_loaded() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();
        let locator = SessionLocator {
            session_id: "acp-hist-1".into(),
            directory: directory.clone()
        };

        let task = run(
            reader,
            writer,
            directory.clone(),
            Some(locator),
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let load = _read_frame(&mut peer_reader).await;
            assert_eq!(load["method"], "session/load");
            assert_eq!(load["params"]["sessionId"], "acp-hist-1");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-hist-1",
                        "update": {"sessionUpdate": "user_message_chunk", "content": {"text": "Hello"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-hist-1",
                        "update": {"sessionUpdate": "agent_message_chunk", "content": {"text": "Hi there"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": load["id"],
                    "result": {
                        "models": {
                            "currentModelId": "gemini-4-neon",
                            "availableModels": [{"modelId": "gemini-4-neon", "name": "Gemini 4 Neon"}]
                        }
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Loaded { .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.role == ConversationMessageRole::User && message.text == "Hello"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.role == ConversationMessageRole::Assistant && message.text == "Hi there"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Loaded { session, result: Ok(snap), .. } if session == "acp-hist-1" && !snap.controls.is_empty()
        )));
    });
}

#[test]
#[ignore = "Requires installed Antigravity CLI; performs ACP initialize, session/list, and session/new + session/close without sending prompts."]
fn installed_antigravity_initializes_draft_closes_cleanly_and_lists_history() {
    use crate::{
        HistoryLaunchContext, Provider, ProviderDetection, ProviderDiscovery, ProviderSettings,
        SessionLaunchContext
    };
    use nanika_platform::ExecutableResolver;

    let discovery = ProviderDiscovery::new(ExecutableResolver {
        home: std::env::var_os("HOME").map(PathBuf::from).unwrap(),
        shell: None,
        search_path: std::env::var_os("PATH").unwrap(),
        path_extensions: "".into()
    });
    let installation = discovery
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
    assert!(
        matches!(installation.detection, ProviderDetection::Detected { .. }),
        "unexpected Antigravity detection: {:?}",
        installation.detection
    );
    let executable = installation.executable.unwrap();
    let adapter = Provider::Antigravity.adapter();

    block_on(async {
        let (mut hist_tx, hist_cmds) = futures_channel::mpsc::channel(4);
        let (hist_close_tx, hist_close_rx) = oneshot::channel();
        let hist_close_tx = Mutex::new(Some(hist_close_tx));
        hist_tx
            .try_send(SessionCommand::History {
                query: String::new(),
                cursor: None
            })
            .unwrap();
        adapter
            .run_history(HistoryLaunchContext {
                executable: executable.clone(),
                proxy: None,
                commands: hist_cmds,
                events: Box::new(move |event| {
                    if let SessionEvent::History(result) = event {
                        let page = result.expect("ACP session/list failed");
                        println!("Antigravity history page items: {}", page.sessions.len());
                        if let Some(tx) = hist_close_tx.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                    }
                    Ok(())
                }),
                shutdown: hist_close_rx
            })
            .await
            .unwrap();

        let (_sess_tx, sess_cmds) = futures_channel::mpsc::channel(4);
        let (sess_close_tx, sess_close_rx) = oneshot::channel();
        let sess_close_tx = Mutex::new(Some(sess_close_tx));
        adapter
            .run_session(SessionLaunchContext {
                executable,
                proxy: None,
                directory: std::env::current_dir().unwrap(),
                initial: None,
                commands: sess_cmds,
                events: Box::new(move |event| {
                    if let SessionEvent::DraftConfigured { config, modes, .. } = event {
                        assert!(!config.is_empty());
                        assert!(modes.is_some());
                        if let Some(tx) = sess_close_tx.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                    }
                    Ok(())
                }),
                shutdown: sess_close_rx
            })
            .await
            .unwrap();
    });
}

#[test]
fn mid_turn_controls_long_replay_diff_and_info_update_work_cleanly() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(16);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();
        let (_close_tx, close_rx) = oneshot::channel();

        let task = run(
            reader,
            writer,
            directory.clone(),
            Some(crate::session::SessionLocator {
                session_id: "acp-long-1".into(),
                directory: directory.clone()
            }),
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{"protocolVersion":1}})
            )
            .await;

            let load = _read_frame(&mut peer_reader).await;
            assert_eq!(load["method"], "session/load");
            // Stream > 512 replay updates to ensure replay is not bounded by a 512-frame cap
            for idx in 0..520 {
                _write_frame(
                    &mut peer_writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "method": "session/update",
                        "params": {
                            "sessionId": "acp-long-1",
                            "update": {"sessionUpdate": "agent_message_chunk", "content": {"text": format!("c{idx} ")}}
                        }
                    })
                )
                .await;
            }
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-long-1",
                        "update": {"sessionUpdate": "session_info_update", "title": "Loaded Title"}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": load["id"],
                    "result": {
                        "models": {
                            "currentModelId": "gemini-4-neon",
                            "availableModels": [
                                {"modelId": "gemini-4-neon", "name": "Gemini 4 Neon"},
                                {"modelId": "claude-opus-5-5", "name": "Claude Opus 5.5"}
                            ]
                        },
                        "modes": {
                            "currentModeId": "default",
                            "availableModes": [
                                {"id": "default", "name": "Default"},
                                {"id": "accept-edits", "name": "Accept edits"}
                            ]
                        }
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Loaded { .. }))
                {
                    break;
                }
            }

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Edit a file".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt["method"], "session/prompt");

            // Send mid-turn SetConfig & SetMode while session/prompt is still running
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "claude-opus-5-5".into()
                })
                .unwrap();
            let set_model = _read_frame(&mut peer_reader).await;
            assert_eq!(set_model["method"], "session/set_model");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":set_model["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::SetMode {
                    mode: "accept-edits".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            assert_eq!(set_mode["method"], "session/set_mode");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":set_mode["id"],"result":{}})
            )
            .await;

            // tool_call followed by partial tool_call_update carrying diff output without dropping title
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-long-1",
                        "update": {"sessionUpdate": "tool_call", "toolCallId": "tc-edit", "title": "Edit lib.rs", "status": "in_progress"}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-long-1",
                        "update": {
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "tc-edit",
                            "status": "completed",
                            "content": [{"type": "diff", "path": "src/lib.rs", "oldText": "a", "newText": "b"}]
                        }
                    }
                })
            )
            .await;

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Title { title: Some(title), .. } if title == "Loaded Title"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Configured { config, .. }
                if config.iter().any(|c| c.id == "model" && c.current_value == "claude-opus-5-5")
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Configured { modes: Some(modes), .. } if modes.current_mode_id == "accept-edits"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. }
                if message.id == "acp-tool-tc-edit"
                    && message.status == Some(ProviderToolStatus::Completed)
                    && message.summary
                        == Some(crate::ProviderMessage::activity_summary(
                            "conversation-activity-used",
                            "Edit lib.rs"
                        ))
                    && message.text.contains("src/lib.rs")
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 1,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
    });
}

#[test]
fn load_failure_emits_error_and_shutdown_aborts_startup() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let (_close_tx, close_rx) = oneshot::channel();
        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            Some(crate::session::SessionLocator {
                session_id: "acp-missing".into(),
                directory: std::env::temp_dir()
            }),
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{"protocolVersion":1}})
            )
            .await;
            let load = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":load["id"],"error":{"code":-32002,"message":"Session not found"}})
            )
            .await;
            drop(sender);
        };

        let (result, ()) = zip(task, script).await;
        assert!(result.is_err());
        assert!(events.lock().unwrap().iter().any(|event| matches!(
            event,
            SessionEvent::Loaded {
                session,
                result: Err(msg),
                ..
            } if session == "acp-missing" && msg.to_string().contains("Session not found")
        )));

        let ((r2, w2), _keep_peer) = duplex_pair();
        let (_tx2, cmds2) = futures_channel::mpsc::channel(4);
        let (close_tx2, close_rx2) = oneshot::channel();
        let _ = close_tx2.send(());
        let res2 = run(
            r2,
            w2,
            std::env::temp_dir(),
            None,
            cmds2,
            |_| Ok(()),
            close_rx2
        )
        .await;
        assert!(res2.is_ok());
    });
}

#[test]
fn mid_turn_mode_failure_null_modes_fallback_and_error_null_work() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let (_close_tx, close_rx) = oneshot::channel();
        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{"protocolVersion":1}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": new_sess["id"],
                    "error": null,
                    "result": {
                        "sessionId": "acp-null-modes",
                        "modes": null,
                        "configOptions": [{
                            "id": "mode",
                            "category": "mode",
                            "type": "select",
                            "currentValue": "default",
                            "options": [
                                {"value": "default", "name": "Default"},
                                {"value": "plan", "name": "Plan"}
                            ]
                        }]
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Start".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt["method"], "session/prompt");

            sender
                .try_send(SessionCommand::SetMode {
                    mode: "plan".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_mode["id"],
                    "error": {"code": -32000, "message": "Mode rejected."}
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Rename {
                    submission: 2,
                    title: "Ignore".into()
                })
                .unwrap();

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::DraftConfigured { modes: Some(modes), .. } if modes.current_mode_id == "default"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Failed { operation: "configure", error } if error == "Mode rejected."
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Renamed {
                submission: 2,
                result: Err(_),
                ..
            }
        )));
    });
}

#[test]
fn failed_first_turn_still_publishes_resumable_on_second_turn_and_forwards_permission_errors() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());

        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-retry-1"}})
            )
            .await;

            // Turn 1 promotes draft (draft_unused = false) and fails immediately with RPC error.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "First attempt".into()
                })
                .unwrap();
            let prompt1 = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt1["id"],"error":{"code":-32000,"message":"Transient failure"}})
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events.lock().unwrap().iter().any(|event| {
                    matches!(
                        event,
                        SessionEvent::Finished {
                            submission: 1,
                            result: Err(_)
                        }
                    )
                }) {
                    break;
                }
            }
            assert!(
                !events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Resumable { .. }))
            );

            // Turn 2 receives streaming update -> must publish Resumable even before turn finishes.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "Second attempt".into()
                })
                .unwrap();
            let prompt2 = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-retry-1",
                        "update": {
                            "sessionUpdate": "agent_message_chunk",
                            "content": {"type": "text", "text": "Streaming ok"}
                        }
                    }
                })
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Resumable { .. }))
                {
                    break;
                }
            }

            // Permission responder error must be sent as JSON-RPC error, not fabricated cancellation.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 99,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "acp-retry-1",
                        "options": [{"optionId": "allow", "name": "Allow"}],
                        "toolCall": {"kind": "execute", "name": "Bash", "args": {"command": "ls"}}
                    }
                })
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let responder = {
                    let mut guard = events.lock().unwrap();
                    guard.iter_mut().find_map(|event| {
                        if let SessionEvent::Permission { .. } = event {
                            let owned =
                                std::mem::replace(event, SessionEvent::Commands(Vec::new()));
                            if let SessionEvent::Permission { responder, .. } = owned {
                                return Some(responder);
                            }
                        }
                        None
                    })
                };
                if let Some(responder) = responder {
                    responder
                        .respond_with_error(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "bad payload"
                        ))
                        .unwrap();
                    break;
                }
            }
            let perm_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(perm_reply["id"], 99);
            assert!(perm_reply.get("error").is_some());
            assert_eq!(perm_reply["error"]["code"], -32602);

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt2["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Finished { submission: 2, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
    });
}

#[test]
fn non_turn_updates_and_invalid_permission_do_not_publish_resumable_on_failed_turn() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());

        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-fail-1"}})
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Try prompt".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;

            // Send metadata-only update, foreign sessionId chunk, and invalid permission before failing the turn.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-fail-1",
                        "update": {"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "plan"}]}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "other-session",
                        "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Wrong session"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 77,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "acp-fail-1",
                        "options": []
                    }
                })
            )
            .await;
            let err_reply = _read_frame(&mut peer_reader).await;
            assert!(err_reply.get("error").is_some());

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt["id"],"error":{"code":-32000,"message":"Unauthorized"}})
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(
            !recorded
                .iter()
                .any(|event| matches!(event, SessionEvent::Resumable { .. }))
        );
    });
}

#[test]
fn mid_turn_steer_busy_queue_and_stop_permission_cancel_work_cleanly() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            directory,
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;
            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-steer-1"}})
            )
            .await;

            // Turn 1 starts.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first acp".into()
                })
                .unwrap();
            let prompt1 = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt1["method"], "session/prompt");

            // Mid-turn steer #1: concurrently accepted by ACP.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "concurrent steer".into()
                })
                .unwrap();
            let prompt2 = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt2["method"], "session/prompt");
            assert_eq!(prompt2["params"]["prompt"][0]["text"], "concurrent steer");

            // Mid-turn steer #2: rejected by server as busy -> auto-queued for turn 2.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 3,
                    text: "queued busy fallback".into()
                })
                .unwrap();
            let prompt3 = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt3["method"], "session/prompt");

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt2["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt3["id"],"error":{"code":-32000,"message":"Session already has an active turn in progress"}})
            )
            .await;

            // Permission request arrives during turn 1; Stop must cancel it immediately.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 99,
                    "method": "session/request_permission",
                    "params": {
                        "sessionId": "acp-steer-1",
                        "options": [{"optionId":"allow_once","kind":"allow_once","name":"Allow"}]
                    }
                })
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events.lock().unwrap().iter().any(|e| {
                    matches!(e, SessionEvent::Permission { native_id, .. } if native_id == "acp-perm-99")
                }) {
                    break;
                }
            }

            sender.try_send(SessionCommand::Stop).unwrap();
            let perm_cancel = _read_frame(&mut peer_reader).await;
            assert_eq!(perm_cancel["id"], 99);
            assert_eq!(perm_cancel["result"]["outcome"]["outcome"], "cancelled");

            let cancel_note = _read_frame(&mut peer_reader).await;
            assert_eq!(cancel_note["method"], "session/cancel");

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt1["id"],"result":{"stopReason":"cancelled"}})
            )
            .await;

            // Prompt #3 queued before Stop was cancelled by Stop; a prompt sent AFTER Stop runs as turn 2.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 4,
                    text: "post stop follow up".into()
                })
                .unwrap();
            let rerun4 = _read_frame(&mut peer_reader).await;
            assert_eq!(rerun4["method"], "session/prompt");
            assert_eq!(rerun4["params"]["prompt"][0]["text"], "post stop follow up");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":rerun4["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 4, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity steer/queue test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Steered {
                submission: 2,
                result: Ok(())
            }
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::PermissionResolved { native_id } if native_id == "acp-perm-99"
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 1,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 3,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 4,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
        assert_eq!(
            recorded
                .iter()
                .filter(|e| matches!(
                    e,
                    SessionEvent::Message { message, .. } if message.id == "acp-user-4"
                ))
                .count(),
            1
        );
        assert!(
            !recorded
                .iter()
                .any(|e| matches!(e, SessionEvent::Rejected { .. }))
        );
    });
}

#[test]
fn concurrent_prompts_separate_replies_and_replay_respects_message_id() {
    assert!(!_is_concurrent_prompt_error(&AcpRpcError {
        code: -32000,
        message: "Session already closed".into(),
        data: None
    }));
    assert!(_is_concurrent_prompt_error(&AcpRpcError {
        code: -32000,
        message: "Session already has an active turn in progress".into(),
        data: None
    }));

    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            directory.clone(),
            Some(crate::session::SessionLocator {
                session_id: "acp-seg-1".into(),
                directory
            }),
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let load = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-seg-1",
                        "update": {"sessionUpdate": "user_message_chunk", "messageId": "u1", "content": {"text": "First user"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-seg-1",
                        "update": {"sessionUpdate": "user_message_chunk", "_meta": {"messageId": "u2"}, "content": {"text": "Second user"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":load["id"],"result":{}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Loaded { .. }))
                {
                    break;
                }
            }

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let prompt1 = _read_frame(&mut peer_reader).await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "second".into()
                })
                .unwrap();
            let prompt2 = _read_frame(&mut peer_reader).await;

            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-seg-1",
                        "update": {"sessionUpdate": "agent_message_chunk", "content": {"text": "First reply"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt2["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": "acp-seg-1",
                        "update": {"sessionUpdate": "agent_message_chunk", "content": {"text": "Second reply"}}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":prompt1["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity segmentation test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        let replay_user_ids: Vec<_> = recorded
            .iter()
            .filter_map(|e| match e {
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::User
                        && (message.text == "First user" || message.text == "Second user") =>
                {
                    Some(message.id.clone())
                }
                _ => None
            })
            .collect();
        assert_eq!(replay_user_ids.len(), 2);
        assert_ne!(replay_user_ids[0], replay_user_ids[1]);

        let assistant_ids: Vec<_> = recorded
            .iter()
            .filter_map(|e| match e {
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::Assistant =>
                {
                    Some(message.id.clone())
                }
                _ => None
            })
            .collect();
        assert_eq!(assistant_ids.len(), 2);
        assert_ne!(assistant_ids[0], assistant_ids[1]);
    });
}

#[test]
fn updates_preserve_native_timestamps_and_keep_missing_timestamps_none() {
    let mut mapper = UpdateMapper::default();
    let mut config = AcpConfigState::default();
    let events = Mutex::new(Vec::new());

    mapper
        .handle_notification(
            &json!({
                "sessionId": "acp-ts",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "timestamp": "2026-11-16T15:02:19.877Z",
                    "content": {"text": "With update ts"}
                }
            }),
            UpdateTarget {
                session_id: "acp-ts",
                replaying: false,
                draft: false,
                turn_id: Some("turn-1"),
                config: &mut config
            },
            &|event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        )
        .unwrap();

    mapper
        .handle_notification(
            &json!({
                "sessionId": "acp-ts",
                "_meta": {"timestamp": "2026-11-16T15:02:25Z"},
                "update": {
                    "sessionUpdate": "user_message_chunk",
                    "content": {"text": "With meta ts"}
                }
            }),
            UpdateTarget {
                session_id: "acp-ts",
                replaying: true,
                draft: false,
                turn_id: None,
                config: &mut config
            },
            &|event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        )
        .unwrap();

    mapper
        .handle_notification(
            &json!({
                "sessionId": "acp-ts",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "messageId": "m-none",
                    "content": {"text": "No ts"}
                }
            }),
            UpdateTarget {
                session_id: "acp-ts",
                replaying: false,
                draft: false,
                turn_id: Some("turn-1"),
                config: &mut config
            },
            &|event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        )
        .unwrap();

    let recorded = events.into_inner().unwrap();
    let messages: Vec<_> = recorded
        .into_iter()
        .filter_map(|event| match event {
            SessionEvent::Message { message, .. } => Some(message),
            _ => None
        })
        .collect();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].timestamp, Some(1_794_841_339));
    assert_eq!(messages[1].timestamp, Some(1_794_841_345));
    assert_eq!(messages[2].timestamp, None);
}

#[test]
fn antigravity_concurrent_error_after_initial_empties_requeues_prompt_and_republishes_user() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            directory,
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;
            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-requeue"}})
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let p1 = _read_frame(&mut peer_reader).await;
            assert_eq!(p1["method"], "session/prompt");

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "follow up".into()
                })
                .unwrap();
            let p2 = _read_frame(&mut peer_reader).await;
            assert_eq!(p2["method"], "session/prompt");

            // Initial prompt finishes, then active follow-up hits concurrent busy error.
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":p1["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc":"2.0",
                    "id":p2["id"],
                    "error":{"code":-32000,"message":"another prompt is already in progress"}
                })
            )
            .await;

            // Retried prompt must be dispatched on next turn and complete cleanly.
            let p2_retry = _read_frame(&mut peer_reader).await;
            assert_eq!(p2_retry["method"], "session/prompt");
            assert_eq!(p2_retry["params"]["prompt"][0]["text"], "follow up");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":p2_retry["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 2, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity concurrent requeue test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        let saw_initial_turn_1 = recorded.iter().any(|e| {
            matches!(
                e,
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::User
                        && message.id == "acp-user-2"
                        && message.turn_id.as_deref() == Some("turn-1")
            )
        });
        let saw_retry_turn_2 = recorded.iter().any(|e| {
            matches!(
                e,
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::User
                        && message.id == "acp-user-2"
                        && message.turn_id.as_deref() == Some("turn-2")
            )
        });
        assert!(saw_initial_turn_1);
        assert!(saw_retry_turn_2);
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 2,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
    });
}

#[test]
fn antigravity_stopping_cancelled_error_resolves_as_cancelled_and_preserves_queue_order() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = Mutex::new(Vec::new());

        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;
            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-cancel-code"}})
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let p1 = _read_frame(&mut peer_reader).await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "queued before stop".into()
                })
                .unwrap();
            let p2 = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc":"2.0",
                    "id":p2["id"],
                    "error":{"code":-32000,"message":"another prompt is already in progress"}
                })
            )
            .await;
            async_io::Timer::after(Duration::from_millis(10)).await;

            sender.try_send(SessionCommand::Stop).unwrap();
            let _cancel = _read_frame(&mut peer_reader).await;

            // Queue two post-stop prompts while stopping to ensure strict FIFO ordering.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 3,
                    text: "post-stop first".into()
                })
                .unwrap();
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 4,
                    text: "post-stop second".into()
                })
                .unwrap();
            async_io::Timer::after(Duration::from_millis(10)).await;

            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc":"2.0",
                    "id":p1["id"],
                    "error":{"code":-32800,"message":"Request cancelled"}
                })
            )
            .await;

            let p3 = _read_frame(&mut peer_reader).await;
            assert_eq!(p3["params"]["prompt"][0]["text"], "post-stop first");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":p3["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;
            let p4 = _read_frame(&mut peer_reader).await;
            assert_eq!(p4["params"]["prompt"][0]["text"], "post-stop second");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":p4["id"],"result":{"stopReason":"end_turn"}})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 4, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity -32800 cancel test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        for cancelled_sub in [1u32, 2] {
            assert!(recorded.iter().any(|e| matches!(
                e,
                SessionEvent::Finished {
                    submission,
                    result: Ok(ProviderTurnOutcome::Cancelled)
                } if *submission == cancelled_sub
            )));
        }
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 3,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 4,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
    });
}

#[test]
fn second_stop_during_stopping_cancels_post_stop_queued_prompt() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);
        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );
        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;
            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":new_sess["id"],"result":{"sessionId":"acp-second-stop"}})
            )
            .await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let p1 = _read_frame(&mut peer_reader).await;
            sender.try_send(SessionCommand::Stop).unwrap();
            let _cancel = _read_frame(&mut peer_reader).await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "post-stop queued".into()
                })
                .unwrap();
            sender.try_send(SessionCommand::Stop).unwrap();
            async_io::Timer::after(Duration::from_millis(15)).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":p1["id"],"result":{"stopReason":"cancelled"}})
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 1, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };
        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity second stop test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        for sub in [1u32, 2] {
            assert!(recorded.iter().any(|e| matches!(
                e,
                SessionEvent::Finished {
                    submission,
                    result: Ok(ProviderTurnOutcome::Cancelled)
                } if *submission == sub
            )));
        }
    });
}

#[test]
fn passes_through_orchestrator_and_dynamic_thought_level_controls() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let (_close_tx, close_rx) = oneshot::channel();
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let task = run(
            reader,
            writer,
            std::env::temp_dir(),
            None,
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            },
            close_rx
        );

        let model_options = json!([
            {"value": "gemini-4-neon", "name": "Gemini 4 Neon"},
            {"value": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)"},
            {"value": "gemini-pro-orchestrator", "name": "Orchestrator (Carbon)"},
            {"value": "gemini-pro-orchestrator-argon", "name": "Orchestrator (Argon)"}
        ]);

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            let new_sess = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": new_sess["id"],
                    "result": {
                        "sessionId": "acp-orch-1",
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-4-neon",
                                "options": model_options
                            },
                            {
                                "id": "thought_level",
                                "name": "Thinking Level",
                                "category": "thought_level",
                                "type": "select",
                                "currentValue": "high",
                                "options": [
                                    {"value": "low", "name": "Low"},
                                    {"value": "medium", "name": "Medium"},
                                    {"value": "high", "name": "High"},
                                    {"value": "xhigh", "name": "Extra"}
                                ]
                            }
                        ]
                    }
                })
            )
            .await;

            // 1. Update thought_level directly.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "thought_level".into(),
                    value: "medium".into()
                })
                .unwrap();
            let set_thought = _read_frame(&mut peer_reader).await;
            assert_eq!(set_thought["method"], "session/set_config_option");
            assert_eq!(set_thought["params"]["configId"], "thought_level");
            assert_eq!(set_thought["params"]["value"], "medium");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_thought["id"],
                    "result": {
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-4-neon",
                                "options": model_options
                            },
                            {
                                "id": "thought_level",
                                "name": "Thinking Level",
                                "category": "thought_level",
                                "type": "select",
                                "currentValue": "medium",
                                "options": [
                                    {"value": "low", "name": "Low"},
                                    {"value": "medium", "name": "Medium"},
                                    {"value": "high", "name": "High"},
                                    {"value": "xhigh", "name": "Extra"}
                                ]
                            }
                        ]
                    }
                })
            )
            .await;

            // 2. Select folded Orchestrator: sends default Neon variant and exposes Executor Segmented control.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "__orchestrator__".into()
                })
                .unwrap();
            let set_orch = _read_frame(&mut peer_reader).await;
            assert_eq!(set_orch["params"]["configId"], "model");
            assert_eq!(set_orch["params"]["value"], "gemini-pro-orchestrator-neon");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_orch["id"],
                    "result": {
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-pro-orchestrator-neon",
                                "options": model_options
                            }
                        ]
                    }
                })
            )
            .await;

            // 3. Switch Executor variant to Carbon.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "executor".into(),
                    value: "gemini-pro-orchestrator".into()
                })
                .unwrap();
            let set_executor = _read_frame(&mut peer_reader).await;
            assert_eq!(set_executor["params"]["configId"], "model");
            assert_eq!(set_executor["params"]["value"], "gemini-pro-orchestrator");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_executor["id"],
                    "result": {
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-pro-orchestrator",
                                "options": model_options
                            }
                        ]
                    }
                })
            )
            .await;

            // 4. Switch back to single model with thought_level restored.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "gemini-4-neon".into()
                })
                .unwrap();
            let set_single = _read_frame(&mut peer_reader).await;
            assert_eq!(set_single["params"]["value"], "gemini-4-neon");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_single["id"],
                    "result": {
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-4-neon",
                                "options": model_options
                            },
                            {
                                "id": "thought_level",
                                "name": "Thinking Level",
                                "category": "thought_level",
                                "type": "select",
                                "currentValue": "high",
                                "options": [
                                    {"value": "low", "name": "Low"},
                                    {"value": "medium", "name": "Medium"},
                                    {"value": "high", "name": "High"},
                                    {"value": "xhigh", "name": "Extra"}
                                ]
                            }
                        ]
                    }
                })
            )
            .await;

            // 5. Switch back to Orchestrator: remembers Carbon.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "__orchestrator__".into()
                })
                .unwrap();
            let set_orch_again = _read_frame(&mut peer_reader).await;
            assert_eq!(set_orch_again["params"]["configId"], "model");
            assert_eq!(set_orch_again["params"]["value"], "gemini-pro-orchestrator");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": set_orch_again["id"],
                    "result": {
                        "configOptions": [
                            {
                                "id": "model",
                                "name": "Model",
                                "category": "model",
                                "type": "select",
                                "currentValue": "gemini-pro-orchestrator",
                                "options": model_options
                            }
                        ]
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let remembered = events.lock().unwrap().iter().any(|e| match e {
                    SessionEvent::DraftConfigured { config, .. } => {
                        config.len() == 2
                            && config[0].current_value == "__orchestrator__"
                            && config[1].id == "executor"
                            && config[1].current_value == "gemini-pro-orchestrator"
                    }
                    _ => false
                });
                if remembered {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("antigravity orchestrator passthrough test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        let initial = recorded
            .iter()
            .find_map(|e| match e {
                SessionEvent::DraftConfigured { config, .. } => Some(config),
                _ => None
            })
            .unwrap();
        assert_eq!(initial.len(), 2);
        assert_eq!(initial[0].id, "model");
        assert_eq!(initial[0].options.len(), 2);
        assert_eq!(initial[0].options[0].value, "gemini-4-neon");
        assert_eq!(initial[0].options[1].value, "__orchestrator__");
        assert_eq!(initial[0].options[1].name, "Orchestrator");
        assert_eq!(initial[0].options[1].group.as_deref(), Some("Orchestrator"));
        assert_eq!(initial[1].id, "thought_level");
        assert_eq!(
            initial[1].title,
            Some(nanika_protocol::LocalizedText::Literal(
                "Thinking Level".into()
            ))
        );
        assert_eq!(
            initial[1].presentation,
            Some(nanika_protocol::ConversationSelectPresentation::Scale)
        );
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::DraftConfigured { config, .. }
                if config.len() == 2
                    && config[0].current_value == "__orchestrator__"
                    && config[1].id == "executor"
                    && config[1].title == Some(nanika_protocol::LocalizedText::Literal("Executor".into()))
                    && config[1].presentation == Some(nanika_protocol::ConversationSelectPresentation::Segmented)
                    && config[1].options.len() == 3
                    && config[1].options[0].name == "Neon"
                    && config[1].options[1].name == "Carbon"
                    && config[1].options[2].name == "Argon"
                    && config[1].current_value == "gemini-pro-orchestrator"
        )));
    });
}

#[test]
fn empty_commands_clears_stale_list_and_permission_validates_options_and_non_object_input() {
    let mut mapper = UpdateMapper::default();
    let mut config = AcpConfigState::default();
    let events = Mutex::new(Vec::new());
    mapper
        .handle_notification(
            &json!({
                "sessionId": "acp-cmd",
                "update": {
                    "sessionUpdate": "available_commands_update",
                    "availableCommands": []
                }
            }),
            UpdateTarget {
                session_id: "acp-cmd",
                replaying: false,
                draft: false,
                turn_id: None,
                config: &mut config
            },
            &|event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        )
        .unwrap();
    assert!(matches!(
        events.lock().unwrap().as_slice(),
        [SessionEvent::Commands(cmds)] if cmds.is_empty()
    ));

    let (replies_tx, mut replies_rx) = futures_channel::mpsc::channel(4);
    let event = updates::build_permission_event(
        json!(9),
        &json!({
            "sessionId": "acp-cmd",
            "toolCall": {
                "kind": "execute",
                "name": "Shell",
                "title": "Run check",
                "rawInput": "echo hello"
            },
            "options": [
                {"optionId": "bad id", "name": "Bad Space", "kind": "allow_once"},
                {"optionId": "allow_once", "name": "Allow once", "kind": "allow_once"},
                {"optionId": "allow_once", "name": "Duplicate", "kind": "allow_always"},
                {"optionId": "reject_once", "name": "Decline", "kind": "reject_once"}
            ]
        }),
        "acp-cmd",
        &replies_tx
    )
    .unwrap();
    let SessionEvent::Permission {
        request, responder, ..
    } = event
    else {
        panic!("expected permission event");
    };
    assert_eq!(request.options.len(), 2);
    assert_eq!(request.options[0].id, "allow_once");
    assert_eq!(request.options[1].id, "reject_once");
    assert_eq!(request.input["tool"], "Shell");
    assert_eq!(request.input["description"], "Run check");
    assert_eq!(request.input["rawInput"], "echo hello");
    drop(responder);
    let _ = replies_rx.try_recv();
}
