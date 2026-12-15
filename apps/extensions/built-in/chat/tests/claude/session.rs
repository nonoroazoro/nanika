use super::*;
use crate::test_duplex::{duplex_pair, read_frame as _read_frame, write_frame as _write_frame};
use crate::{ProviderPermissionDecision, ProviderToolStatus};
use futures_lite::{
    future::{block_on, zip},
    io::BufReader
};
use nanika_protocol::ConversationMessageRole;
use std::sync::Mutex;

#[test]
fn draft_configures_models_and_modes_promotes_first_prompt_and_handles_permissions() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: directory.clone(),
                initial: None,
                data_root: None,
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            // 1. initialize control_request
            let init = _read_frame(&mut peer_reader).await;
            assert_eq!(init["type"], "control_request");
            assert_eq!(init["request"]["subtype"], "initialize");
            let init_id = init["request_id"].as_str().unwrap().to_owned();
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init_id,
                        "response": {
                            "commands": [{"name": "compact", "argumentHint": ""}],
                            "models": [
                                {"value": "default", "displayName": "Default"},
                                {"value": "sonnet", "displayName": "Sonnet"}
                            ],
                            "account": {"email": "dev@example.com"},
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            // 2. Switch mode & model while still a draft
            sender
                .try_send(SessionCommand::SetMode {
                    mode: "plan".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            assert_eq!(set_mode["request"]["subtype"], "set_permission_mode");
            assert_eq!(set_mode["request"]["mode"], "plan");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_mode["request_id"], "response": {}}
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "sonnet".into()
                })
                .unwrap();
            let set_model = _read_frame(&mut peer_reader).await;
            assert_eq!(set_model["request"]["subtype"], "set_model");
            assert_eq!(set_model["request"]["model"], "sonnet");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_model["request_id"], "response": {}}
                })
            )
            .await;

            // 3. First prompt promotes draft -> Created + Resumable, streams blocks, asks permission
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Run pwd".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt["type"], "user");
            assert_eq!(prompt["message"]["content"], "Run pwd");

            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-sess-1","permissionMode":"plan"})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"msg-1"}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Working "}}})
            )
            .await;
            // Unknown control request gets explicit error
            _write_frame(
                &mut peer_writer,
                &json!({"type":"control_request","request_id":"unk-1","request":{"subtype":"elicitation"}})
            )
            .await;
            let unk_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(unk_reply["response"]["subtype"], "error");

            // Tool permission request
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_request",
                    "request_id": "perm-1",
                    "request": {
                        "subtype": "can_use_tool",
                        "tool_name": "Bash",
                        "input": {"command": "pwd"},
                        "permission_suggestions": [
                            {"type": "addRules", "destination": "session", "behavior": "allow", "rules": [{"toolName": "Bash", "ruleContent": "pwd"}]},
                            {"type": "addDirectories", "destination": "session", "directories": ["/"]},
                            {"type": "setMode", "destination": "session", "mode": "acceptEdits"},
                            {"type": "addRules", "destination": "userSettings", "behavior": "allow", "rules": [{"toolName": "Bash"}]}
                        ]
                    }
                })
            )
            .await;
            // Drain PermissionResponder from recorded events once it arrives
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let responder = {
                    let mut guard = events.lock().unwrap();
                    guard.iter_mut().find_map(|event| {
                        if let SessionEvent::Permission { native_id, .. } = event
                            && native_id == "perm-1"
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
                        .respond(ProviderPermissionDecision::Selected("allow_session".into()))
                        .unwrap();
                    break;
                }
            }
            let perm_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(perm_reply["response"]["subtype"], "success");
            assert_eq!(perm_reply["response"]["response"]["behavior"], "allow");
            assert_eq!(
                perm_reply["response"]["response"]["updatedPermissions"],
                json!([{"type": "addRules", "destination": "session", "behavior": "allow", "rules": [{"toolName": "Bash", "ruleContent": "pwd"}]}])
            );

            // Final assistant frame duplicates streamed text block 0 (must not re-emit text) + adds tool_use
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "message": {
                        "id": "msg-1",
                        "content": [
                            {"type": "text", "text": "Working "},
                            {"type": "tool_use", "id": "tu-1", "name": "Bash", "input": {"command": "pwd"}}
                        ]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "user",
                    "message": {
                        "role": "user",
                        "content": [{"type":"tool_result","tool_use_id":"tu-1","is_error":false,"content":"/tmp"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":42,"session_id":"claude-sess-1"})
            )
            .await;

            // Second turn repeated Bash permission is NOT auto-allowed by the host: Nanika still prompts the user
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
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "Stop me".into()
                })
                .unwrap();
            let _ = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_request",
                    "request_id": "perm-2",
                    "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "ls"}}
                })
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let responder = {
                    let mut guard = events.lock().unwrap();
                    guard.iter_mut().find_map(|event| {
                        if let SessionEvent::Permission {
                            native_id, request, ..
                        } = event
                            && native_id == "perm-2"
                        {
                            assert!(!request.options.iter().any(|opt| opt.id == "allow_session"));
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
                        .respond(ProviderPermissionDecision::Selected("allow".into()))
                        .unwrap();
                    break;
                }
            }
            let second_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(second_reply["response"]["response"]["behavior"], "allow");
            assert!(
                second_reply["response"]["response"]
                    .get("updatedPermissions")
                    .is_none()
            );

            sender.try_send(SessionCommand::Stop).unwrap();
            let interrupt = _read_frame(&mut peer_reader).await;
            assert_eq!(interrupt["request"]["subtype"], "interrupt");
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"error_during_execution","is_error":true,"duration_ms":12,"session_id":"claude-sess-1"})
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

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::DraftConfigured { modes: Some(modes), config, .. }
                if modes.current_mode_id == "plan"
                    && config.iter().any(|c| c.id == "model" && c.current_value == "sonnet")
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Created(snap, _, _) if snap.session_id == "claude-sess-1"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Resumable { locator } if locator.session_id == "claude-sess-1"
        )));
        let text_chunks: Vec<_> = recorded
            .iter()
            .filter_map(|event| match event {
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::Assistant =>
                {
                    Some(message.text.as_str())
                }
                _ => None
            })
            .collect();
        assert_eq!(text_chunks, vec!["Working "]);
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. }
                if message.id == "claude-tool-tu-1" && message.status == Some(ProviderToolStatus::Completed)
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 2,
                result: Ok(ProviderTurnOutcome::Cancelled)
            }
        )));
    });
}

#[test]
#[ignore = "Requires installed Claude Code CLI; performs initialize handshake and local history scan without sending prompts."]
fn installed_claude_initializes_draft_and_scans_history() {
    use crate::{
        HistoryLaunchContext, Provider, ProviderDetection, ProviderDiscovery, ProviderSettings,
        SessionLaunchContext
    };
    use futures_channel::oneshot;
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
                provider: Provider::Claude,
                enabled: true,
                executable: None,
                proxy: None
            },
            || false
        )
        .unwrap();
    assert!(
        matches!(installation.detection, ProviderDetection::Detected { .. }),
        "unexpected Claude detection: {:?}",
        installation.detection
    );
    let executable = installation.executable.unwrap();
    let adapter = Provider::Claude.adapter();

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
                        let page = result.expect("Claude history scan failed");
                        println!("Claude history page items: {}", page.sessions.len());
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
fn slash_commands_sidechains_set_mode_error_and_multimodal_prompts() {
    let temp_dir = std::env::temp_dir().join(format!("nanika-claude-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).unwrap();
    let img_path = temp_dir.join("pixel.png");
    let file_path = temp_dir.join("notes.rs");
    std::fs::write(&img_path, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();
    std::fs::write(&file_path, "fn main() {}\n").unwrap();

    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory,
                initial: None,
                data_root: None,
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "sonnet", "displayName": "Sonnet"}],
                            "commands": ["compact", "/review"]
                        }
                    }
                })
            )
            .await;

            // SetMode error mid-turn must NOT mutate mode state
            sender
                .try_send(SessionCommand::SetMode {
                    mode: "bypassPermissions".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "error",
                        "request_id": set_mode["request_id"],
                        "error": "bypassPermissions is disabled by policy"
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: crate::ProviderPrompt {
                        parts: vec![
                            nanika_protocol::ConversationPromptPart::Text {
                                text: "Inspect".into()
                            },
                            nanika_protocol::ConversationPromptPart::File {
                                id: "f1".into(),
                                name: "notes.rs".into(),
                                path: file_path.to_string_lossy().into_owned(),
                                size: 13,
                                image: false
                            },
                            nanika_protocol::ConversationPromptPart::File {
                                id: "i1".into(),
                                name: "pixel.png".into(),
                                path: img_path.to_string_lossy().into_owned(),
                                size: 8,
                                image: true
                            },
                        ]
                    }
                })
                .unwrap();

            let prompt_frame = _read_frame(&mut peer_reader).await;
            let content = prompt_frame["message"]["content"].as_array().unwrap();
            assert!(content.iter().any(|b| {
                b["type"] == "text"
                    && b["text"]
                        .as_str()
                        .is_some_and(|t| t.contains(&format!("@{}", file_path.display())))
            }));
            assert!(content.iter().any(|b| {
                b["type"] == "image"
                    && b["source"]["type"] == "base64"
                    && b["source"]["media_type"] == "image/png"
            }));

            // Emitted system init with `slash_commands` fallback + sidechain message that must be dropped
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "claude-media-1",
                    "model": "sonnet",
                    "permissionMode": "default",
                    "slash_commands": ["plan", "cost"]
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "isSidechain": true,
                    "message": {
                        "id": "msg-side",
                        "content": [{"type": "text", "text": "Subagent private note"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "message": {
                        "id": "msg-main",
                        "content": [{"type": "text", "text": "Looked at both."}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":20,"session_id":"claude-media-1"})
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
        assert!(!recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Configured { modes: Some(modes), .. } if modes.current_mode_id == "bypassPermissions"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Commands(cmds) if cmds.contains(&"/plan".to_owned()) && cmds.contains(&"/cost".to_owned())
        )));
        assert!(!recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.text.contains("Subagent private note")
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Message { message, .. } if message.text == "Looked at both."
        )));
    });
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn mid_turn_control_failure_rename_and_null_account_are_handled_honestly() {
    assert_eq!(
        protocol::parse_account(&json!({"account": null})),
        crate::ProviderAccount::Unknown
    );
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let cancel = Arc::new(AtomicBool::new(false));
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "account": null,
                            "models": [{"value": "sonnet", "displayName": "Sonnet"}, {"value": "opus", "displayName": "Opus"}]
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Run turn".into()
                })
                .unwrap();
            let _prompt = _read_frame(&mut peer_reader).await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "opus".into()
                })
                .unwrap();
            let set_model = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "error",
                        "request_id": set_model["request_id"],
                        "error": "Model unavailable mid-turn."
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Rename {
                    submission: 2,
                    title: "Renamed".into()
                })
                .unwrap();

            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":5,"session_id":"claude-mid-1"})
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
            SessionEvent::Account(Ok(crate::ProviderAccount::Unknown))
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Failed { operation: "configure", error } if error == "Model unavailable mid-turn."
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
fn resumed_session_replays_history_accepts_prompts_merges_commands_and_dedups_interleaved_blocks() {
    let temp_dir =
        std::env::temp_dir().join(format!("nanika-claude-resume-{}", std::process::id()));
    let project_dir = temp_dir.join("projects").join("-tmp-repo");
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&project_dir).unwrap();
    let session_dir = std::env::temp_dir();
    std::fs::write(
        project_dir.join("sess-resume.jsonl"),
        format!(
            "{}\n{}\n",
            json!({"type":"user","uuid":"u1","sessionId":"sess-resume","cwd":session_dir,"message":{"role":"user","content":"Previous prompt"}}),
            json!({"type":"assistant","uuid":"a1","message":{"id":"msg_0","content":[{"type":"text","text":"Previous answer"}]}})
        )
    )
    .unwrap();

    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let cancel = Arc::new(AtomicBool::new(false));
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: session_dir.clone(),
                initial: Some(SessionLocator {
                    session_id: "sess-resume".into(),
                    directory: session_dir.clone()
                }),
                data_root: Some(temp_dir.clone()),
                cancel: Arc::clone(&cancel)
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "commands": [
                                {"name": "review", "argumentHint": "<target>"},
                                {"name": "doctor", "argumentHint": ""}
                            ],
                            "models": [{"value": "sonnet", "displayName": "Sonnet"}],
                            "account": {"email": "dev@example.com"},
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            // Wait until history replay finishes and Loaded is emitted before sending Prompt.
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
            assert!(!cancel.load(std::sync::atomic::Ordering::Acquire));

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "Continue".into()
                })
                .unwrap();
            let prompt = _read_frame(&mut peer_reader).await;
            assert_eq!(prompt["type"], "user");

            // system/init omits /doctor and drops argumentHint on /review, adds /compact.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "sess-resume",
                    "slash_commands": ["review", "compact"]
                })
            )
            .await;
            // Late unmatched interrupt error response while idle/running must not emit configure failure.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "error",
                        "request_id": "late-unknown-id",
                        "error": "Already finished"
                    }
                })
            )
            .await;

            // Interleaved streaming: thinking block 0 + partial text block 1, split assistant frame for block 0, then remaining delta + final block 1.
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"msg-interleave"}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Step 1"}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"content_block_stop","index":0}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hello "}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "message": {
                        "id": "msg-interleave",
                        "content": [{"type": "thinking", "thinking": "Step 1"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"world"}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "message": {
                        "id": "msg-interleave",
                        "content": [{"type": "text", "text": "Hello world"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":10,"session_id":"sess-resume"})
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
            SessionEvent::Message { message, append: false, .. } if message.text == "Previous answer"
        )));
        assert!(recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Finished {
                submission: 1,
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
        assert!(!recorded.iter().any(|event| matches!(
            event,
            SessionEvent::Failed {
                operation: "configure",
                ..
            }
        )));
        let latest_commands = recorded
            .iter()
            .rev()
            .find_map(|event| match event {
                SessionEvent::Commands(cmds) => Some(cmds.clone()),
                _ => None
            })
            .unwrap();
        assert_eq!(latest_commands, vec!["/review ", "/doctor", "/compact"]);

        let streamed_text: String = recorded
            .iter()
            .filter_map(|event| match event {
                SessionEvent::Message { message, .. }
                    if message.role == ConversationMessageRole::Assistant && !message.activity =>
                {
                    Some(message.text.as_str())
                }
                _ => None
            })
            .collect();
        assert_eq!(streamed_text, "Previous answerHello world");
    });

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn permission_responder_error_sends_control_response_error_not_fake_decline() {
    let (mut sender, mut receiver) = futures_channel::mpsc::channel(4);
    let action = approval::handle_control_request(
        "sess-1",
        "req-err",
        &json!({
            "subtype": "can_use_tool",
            "tool_name": "Bash",
            "input": {"command": "echo hi"}
        }),
        &sender
    );
    let responder = match action {
        ControlAction::PromptUser(SessionEvent::Permission { responder, .. }) => responder,
        _ => panic!("expected PromptUser")
    };
    responder
        .respond_with_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "details too large"
        ))
        .unwrap();
    sender.close_channel();
    let decision = block_on(receiver.next()).unwrap();
    let reply = approval::finish_decision(decision);
    assert_eq!(reply["type"], "control_response");
    assert_eq!(reply["response"]["subtype"], "error");
    assert_eq!(reply["response"]["request_id"], "req-err");
    assert!(
        reply["response"]["error"]
            .as_str()
            .unwrap()
            .contains("details too large")
    );
}

#[test]
fn interleaved_prefix_collision_does_not_steal_active_stream_buffer() {
    let mut state = TurnContentState::default();
    let _ = state.process_stream_event(
        &json!({"type":"message_start","message":{"id":"msg-prefix"}}),
        Some("t1"),
        None
    );
    let _ = state.process_stream_event(
        &json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Step 1"}}),
        Some("t1"),
        None
    );
    let _ = state.process_stream_event(
        &json!({"type":"content_block_stop","index":0}),
        Some("t1"),
        None
    );
    let _ = state.process_stream_event(
        &json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Step 1"}}),
        Some("t1"),
        None
    );
    // Split assistant frame for block 0 arrives while block 1 currently starts with the same prefix.
    let mid = state.process_assistant(
        &json!({
            "type": "assistant",
            "message": {"id": "msg-prefix", "content": [{"type": "text", "text": "Step 1"}]}
        }),
        Some("t1")
    );
    assert!(mid.is_empty());

    let _ = state.process_stream_event(
        &json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":": details"}}),
        Some("t1"),
        None
    );
    let _ = state.process_stream_event(
        &json!({"type":"content_block_stop","index":1}),
        Some("t1"),
        None
    );
    let final_snap = state.process_assistant(
        &json!({
            "type": "assistant",
            "message": {"id": "msg-prefix", "content": [{"type": "text", "text": "Step 1: details"}]}
        }),
        Some("t1")
    );
    assert!(final_snap.is_empty());
}

#[test]
fn mid_turn_steer_subagent_permission_and_stop_queue_work_cleanly() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: directory.clone(),
                initial: None,
                data_root: None,
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            // Turn 1 starts.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first turn".into()
                })
                .unwrap();
            let first_msg = _read_frame(&mut peer_reader).await;
            assert_eq!(first_msg["type"], "user");

            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "claude-steer-1",
                    "tools": []
                })
            )
            .await;
            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Created(..)))
                {
                    break;
                }
            }

            // Send mid-turn steer while turn 1 is active.
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "steer mid turn".into()
                })
                .unwrap();
            let steer_msg = _read_frame(&mut peer_reader).await;
            assert_eq!(steer_msg["type"], "user");
            assert_eq!(steer_msg["session_id"], "claude-steer-1");
            assert_eq!(steer_msg["message"]["content"], "steer mid turn");

            // Subagent control_request with parent_tool_use_id must still reach permission handling.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_request",
                    "request_id": "sub-perm-1",
                    "session_id": "claude-steer-1",
                    "parent_tool_use_id": "toolu-agent-1",
                    "request": {
                        "subtype": "can_use_tool",
                        "tool_name": "Bash",
                        "input": {"command": "echo hi"}
                    }
                })
            )
            .await;
            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                let ready = events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Permission { native_id, .. } if native_id == "sub-perm-1"));
                if ready {
                    break;
                }
            }

            // Stop immediately denies pending permission and sends interrupt; follow-up queues for turn 2.
            sender.try_send(SessionCommand::Stop).unwrap();
            let deny_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(deny_reply["type"], "control_response");
            assert_eq!(deny_reply["response"]["request_id"], "sub-perm-1");
            assert_eq!(deny_reply["response"]["response"]["behavior"], "deny");

            let interrupt = _read_frame(&mut peer_reader).await;
            assert_eq!(interrupt["type"], "control_request");
            assert_eq!(interrupt["request"]["subtype"], "interrupt");

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 3,
                    text: "after stop".into()
                })
                .unwrap();

            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": interrupt["request_id"], "response": {}}
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "interrupted",
                    "session_id": "claude-steer-1"
                })
            )
            .await;

            // Turn 2 runs automatically from queued prompt.
            let queued_msg = _read_frame(&mut peer_reader).await;
            assert_eq!(queued_msg["type"], "user");
            assert_eq!(queued_msg["message"]["content"], "after stop");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "session_id": "claude-steer-1"
                })
            )
            .await;

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { submission: 3, .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(std::time::Duration::from_secs(3)).await;
            panic!("claude steer/queue test timed out");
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
            SessionEvent::PermissionResolved { native_id } if native_id == "sub-perm-1"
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
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
        assert!(
            !recorded
                .iter()
                .any(|e| matches!(e, SessionEvent::Rejected { .. }))
        );
    });
}

#[test]
fn continuation_turn_after_idle_emits_turn_started_allows_permission_and_finishes() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "turn one".into()
                })
                .unwrap();
            let _ = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-cont-1","tools":[]})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":3,"session_id":"claude-cont-1"})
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

            // While idle, Claude starts a continuation turn (e.g., internal queued steer).
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "stream_event",
                    "session_id": "claude-cont-1",
                    "event": {
                        "type": "content_block_delta",
                        "index": 0,
                        "delta": {"type": "text_delta", "text": "Continued reply"}
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_request",
                    "request_id": "cont-perm-1",
                    "session_id": "claude-cont-1",
                    "request": {
                        "subtype": "can_use_tool",
                        "tool_name": "Bash",
                        "input": {"command": "pwd"}
                    }
                })
            )
            .await;
            let reply = loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                let mut guard = events.lock().unwrap();
                if let Some(pos) = guard.iter().position(|event| {
                    matches!(
                        event,
                        SessionEvent::Permission { native_id, .. } if native_id == "cont-perm-1"
                    )
                }) {
                    let owned = guard.remove(pos);
                    if let SessionEvent::Permission { responder, .. } = owned {
                        break responder;
                    }
                }
            };
            reply
                .respond(crate::ProviderPermissionDecision::Selected("allow".into()))
                .unwrap();
            let control_reply = _read_frame(&mut peer_reader).await;
            assert_eq!(control_reply["response"]["request_id"], "cont-perm-1");

            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":4,"session_id":"claude-cont-1"})
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::TurnFinished { .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("claude continuation turn test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(
            recorded
                .iter()
                .any(|e| matches!(e, SessionEvent::TurnStarted))
        );
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::TurnFinished {
                result: Ok(ProviderTurnOutcome::Completed)
            }
        )));
    });
}

#[test]
fn streamed_claude_blocks_backfill_native_timestamp_without_duplication() {
    let mut state = TurnContentState::default();
    let _ = state.process_stream_event(
        &json!({"type":"message_start","message":{"id":"msg-ts"}}),
        Some("t1"),
        None
    );
    let delta = state
        .process_stream_event(
            &json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Streamed text"}}),
            Some("t1"),
            None
        )
        .expect("streamed delta");
    assert_eq!(delta.0.timestamp, None);
    let streamed_id = delta.0.id.clone();

    let backfill = state.process_assistant(
        &json!({
            "type": "assistant",
            "timestamp": "2026-11-16T15:02:19.877Z",
            "message": {"id": "msg-ts", "content": [{"type": "text", "text": "Streamed text"}]}
        }),
        Some("t1")
    );
    assert_eq!(backfill.len(), 1);
    assert_eq!(backfill[0].0.id, streamed_id);
    assert!(backfill[0].0.text.is_empty());
    assert_eq!(backfill[0].0.timestamp, Some(1_794_841_339));
    assert!(backfill[0].1);

    let duplicate = state.process_assistant(
        &json!({
            "type": "assistant",
            "timestamp": "2026-11-16T15:02:19.877Z",
            "message": {"id": "msg-ts", "content": [{"type": "text", "text": "Streamed text"}]}
        }),
        Some("t1")
    );
    assert!(duplicate.is_empty());
}

#[test]
fn api_error_assistant_frame_is_skipped_and_only_result_error_emits() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "ping".into()
                })
                .unwrap();
            let _ = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-err-1","tools":[]})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "isApiErrorMessage": true,
                    "session_id": "claude-err-1",
                    "message": {
                        "id": "msg-api-err",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "API Error: Connection refused (ECONNREFUSED)"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "error_during_execution",
                    "is_error": true,
                    "result": "API Error: Connection refused (ECONNREFUSED)",
                    "duration_ms": 5,
                    "session_id": "claude-err-1"
                })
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
            panic!("claude api error test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(
            !recorded.iter().any(|e| matches!(
                e,
                SessionEvent::Message { message, .. }
                    if message.role == nanika_protocol::ConversationMessageRole::Assistant
            )),
            "duplicate isApiErrorMessage assistant frame must not emit an Assistant Message event"
        );
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 1,
                result: Err(_)
            }
        )));
    });
}

#[test]
fn claude_uses_api_error_message_fallback_when_result_error_is_empty() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "ping".into()
                })
                .unwrap();
            let _ = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-err-fallback","tools":[]})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "isApiErrorMessage": true,
                    "session_id": "claude-err-fallback",
                    "message": {
                        "id": "msg-api-err-2",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "API Error: Proxy connection refused"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "error_during_execution",
                    "is_error": true,
                    "result": "",
                    "duration_ms": 5,
                    "session_id": "claude-err-fallback"
                })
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
            panic!("claude fallback error test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Finished {
                submission: 1,
                result: Err(error)
            } if error.to_string() == "API Error: Proxy connection refused"
        )));
    });
}

#[test]
fn claude_parses_non_empty_error_entry_past_empty_items_and_surfaces_idle_api_errors() {
    let error = _parse_turn_result(
        &json!({
            "type": "result",
            "subtype": "error_during_execution",
            "is_error": true,
            "result": "",
            "errors": ["", "   ", "Real upstream failure"]
        }),
        false,
        None
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "Real upstream failure");

    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "isApiErrorMessage": true,
                    "session_id": "claude-idle",
                    "message": {
                        "id": "msg-idle-err",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "API Error: Idle gateway failure"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "error_during_execution",
                    "is_error": true,
                    "result": "",
                    "duration_ms": 2,
                    "session_id": "claude-idle"
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::TurnFinished { result: Err(_) }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("claude idle api error test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::TurnFinished { result: Err(error) }
                if error.to_string() == "API Error: Idle gateway failure"
        )));
    });
}

#[test]
fn claude_init_buffers_turn_frames_and_continuation_ids_increment() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            // Buffer first continuation turn frame during SetConfig control_exchange.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "default".into()
                })
                .unwrap();
            let set_model = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "session_id": "claude-cont",
                    "message": {
                        "id": "msg-cont-1",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "Continuation 1"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "is_error": false,
                    "duration_ms": 10,
                    "session_id": "claude-cont"
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_model["request_id"], "response": {}}
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::TurnTiming { turn_id, .. } if turn_id == "turn-cont-1"))
                {
                    break;
                }
            }

            // Second autonomous continuation increments sequence to turn-cont-2.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "session_id": "claude-cont",
                    "message": {
                        "id": "msg-cont-2",
                        "role": "assistant",
                        "content": [{"type": "text", "text": "Continuation 2"}]
                    }
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "is_error": false,
                    "duration_ms": 11,
                    "session_id": "claude-cont"
                })
            )
            .await;
            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::TurnTiming { turn_id, .. } if turn_id == "turn-cont-2"))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("claude control buffer & continuation id test timed out");
        })
        .await;
        result.unwrap();
    });
}

#[test]
fn claude_stop_cancels_pre_stop_queued_prompts_only() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let _p1 = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-stop-q","tools":[]})
            )
            .await;

            sender.try_send(SessionCommand::Stop).unwrap();
            let interrupt1 = _read_frame(&mut peer_reader).await;
            assert_eq!(interrupt1["request"]["subtype"], "interrupt");
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "second turn".into()
                })
                .unwrap();
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 3,
                    text: "queued before stop".into()
                })
                .unwrap();
            async_io::Timer::after(Duration::from_millis(10)).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"control_response","response":{"subtype":"success","request_id":interrupt1["request_id"],"response":{}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"interrupted","is_error":false,"duration_ms":4,"session_id":"claude-stop-q"})
            )
            .await;

            // Turn 2 runs Prompt 2 while Prompt 3 stays in pending_prompts; Stop cancels Prompt 3 only.
            let p2 = _read_frame(&mut peer_reader).await;
            assert_eq!(p2["message"]["content"], "second turn");
            sender.try_send(SessionCommand::Stop).unwrap();
            let interrupt2 = _read_frame(&mut peer_reader).await;
            assert_eq!(interrupt2["request"]["subtype"], "interrupt");
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 4,
                    text: "after stop".into()
                })
                .unwrap();
            async_io::Timer::after(Duration::from_millis(10)).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"control_response","response":{"subtype":"success","request_id":interrupt2["request_id"],"response":{}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"interrupted","is_error":false,"duration_ms":5,"session_id":"claude-stop-q"})
            )
            .await;

            let p4 = _read_frame(&mut peer_reader).await;
            assert_eq!(p4["message"]["content"], "after stop");
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"success","is_error":false,"duration_ms":6,"session_id":"claude-stop-q"})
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
            panic!("claude stop queued prompt test timed out");
        })
        .await;
        result.unwrap();
        let recorded = events.lock().unwrap();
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
    });
}

#[test]
fn second_stop_during_stopping_cancels_post_stop_queued_prompt() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);
        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Arc::new(Mutex::new(Vec::new()));
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "first".into()
                })
                .unwrap();
            let _p1 = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"system","subtype":"init","session_id":"claude-stop-2","tools":[]})
            )
            .await;
            sender.try_send(SessionCommand::Stop).unwrap();
            let interrupt = _read_frame(&mut peer_reader).await;
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 2,
                    text: "queued during stop".into()
                })
                .unwrap();
            sender.try_send(SessionCommand::Stop).unwrap();
            async_io::Timer::after(Duration::from_millis(15)).await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"control_response","response":{"subtype":"success","request_id":interrupt["request_id"],"response":{}}})
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type":"result","subtype":"interrupted","is_error":false,"duration_ms":4,"session_id":"claude-stop-2"})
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
            panic!("claude second stop test timed out");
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
fn discovers_effort_via_get_settings_and_updates_via_apply_flag_settings() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: directory.clone(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            assert_eq!(init["request"]["subtype"], "initialize");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [
                                {
                                    "value": "default",
                                    "resolvedModel": "claude-opus-5-5",
                                    "displayName": "Default (recommended)",
                                    "supportsEffort": true,
                                    "supportedEffortLevels": ["low", "medium", "high", "xhigh", "max"]
                                },
                                {
                                    "value": "sonnet",
                                    "resolvedModel": "claude-sonnet-5-5",
                                    "displayName": "Sonnet",
                                    "supportsEffort": true,
                                    "supportedEffortLevels": ["low", "medium", "high"]
                                },
                                {
                                    "value": "haiku",
                                    "resolvedModel": "claude-haiku-5-5",
                                    "displayName": "Haiku",
                                    "supportsEffort": false,
                                    "supportedEffortLevels": []
                                }
                            ],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            let get_settings = _read_frame(&mut peer_reader).await;
            assert_eq!(get_settings["request"]["subtype"], "get_settings");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": get_settings["request_id"],
                        "response": {
                            "effective": {
                                "modelSettings": {
                                    "claude-opus-5-5": {"effortLevel": "xhigh"}
                                }
                            }
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "effort".into(),
                    value: "max".into()
                })
                .unwrap();
            let set_effort = _read_frame(&mut peer_reader).await;
            assert_eq!(set_effort["request"]["subtype"], "apply_flag_settings");
            assert_eq!(set_effort["request"]["settings"]["effortLevel"], "max");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_effort["request_id"], "response": {}}
                })
            )
            .await;

            // Switching Opus(max) -> Sonnet clamps displayed effort to high, then switching back restores max.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "sonnet".into()
                })
                .unwrap();
            let set_sonnet = _read_frame(&mut peer_reader).await;
            assert_eq!(set_sonnet["request"]["model"], "sonnet");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_sonnet["request_id"], "response": {}}
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "default".into()
                })
                .unwrap();
            let set_opus = _read_frame(&mut peer_reader).await;
            assert_eq!(set_opus["request"]["model"], "default");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_opus["request_id"], "response": {}}
                })
            )
            .await;

            // Switching to Haiku (supportsEffort: false) drops the effort control cleanly.
            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "haiku".into()
                })
                .unwrap();
            let set_model = _read_frame(&mut peer_reader).await;
            assert_eq!(set_model["request"]["subtype"], "set_model");
            assert_eq!(set_model["request"]["model"], "haiku");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_model["request_id"], "response": {}}
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events.lock().unwrap().iter().any(|e| match e {
                    SessionEvent::DraftConfigured { config, .. } => {
                        config.len() == 1 && config[0].current_value == "haiku"
                    }
                    _ => false
                }) {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("claude effort test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::DraftConfigured { config, .. }
                if config.len() == 2
                    && config[0].current_value == "default"
                    && config[1].id == "effort"
                    && config[1].current_value == "xhigh"
                    && config[1].presentation
                        == Some(nanika_protocol::ConversationSelectPresentation::Scale)
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::DraftConfigured { config, .. }
                if config.len() == 2 && config[1].id == "effort" && config[1].current_value == "max"
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::DraftConfigured { config, .. }
                if config.len() == 2
                    && config[0].current_value == "sonnet"
                    && config[1].current_value == "high"
        )));
        assert!(
            recorded
                .iter()
                .filter(|e| matches!(
                    e,
                    SessionEvent::DraftConfigured { config, .. }
                        if config.len() == 2
                            && config[0].current_value == "default"
                            && config[1].current_value == "max"
                ))
                .count()
                >= 2
        );
    });
}

#[test]
fn model_settings_effort_does_not_leak_and_init_resolves_canonical_model() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [
                                {
                                    "value": "default",
                                    "displayName": "Opus 5.5",
                                    "resolvedModel": "claude-opus-5-5",
                                    "supportsEffort": true,
                                    "supportedEffortLevels": ["low", "high", "max"]
                                },
                                {
                                    "value": "sonnet",
                                    "displayName": "Sonnet 5.5",
                                    "resolvedModel": "claude-sonnet-5-5",
                                    "supportsEffort": true,
                                    "supportedEffortLevels": ["low", "high"]
                                }
                            ]
                        }
                    }
                })
            )
            .await;

            // Only Opus has a modelSettings entry; Sonnet must fall back to default "high", not "low".
            let get_settings = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": get_settings["request_id"],
                        "response": {
                            "effective": {
                                "modelSettings": {
                                    "claude-opus-5-5": {"effortLevel": "low"}
                                }
                            }
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::SetConfig {
                    config: "model".into(),
                    value: "sonnet".into()
                })
                .unwrap();
            let set_sonnet = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {"subtype": "success", "request_id": set_sonnet["request_id"], "response": {}}
                })
            )
            .await;

            // Send a prompt whose system/init frame reports a different canonical model ID ("default").
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "hi".into()
                })
                .unwrap();
            let user_msg = _read_frame(&mut peer_reader).await;
            assert_eq!(user_msg["type"], "user");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "sess-canon",
                    "model": "claude-opus-5-5",
                    "permissionMode": "default"
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({"type": "result", "subtype": "success", "session_id": "sess-canon", "is_error": false})
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|e| matches!(e, SessionEvent::Finished { .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = futures_lite::future::race(zip(task, script), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("claude resolved model test timed out");
        })
        .await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::DraftConfigured { config, .. }
                if config.len() == 2
                    && config[0].current_value == "sonnet"
                    && config[1].current_value == "high"
        )));
        assert!(recorded.iter().any(|e| matches!(
            e,
            SessionEvent::Configured { config, .. }
                if config.len() == 2
                    && config[0].current_value == "default"
                    && config[1].current_value == "low"
                    && config[1].options.iter().any(|choice| choice.value == "max")
        )));
    });
}

#[test]
fn foreign_session_frames_and_unconfirmed_mid_turn_control_subtypes_are_rejected() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory: std::env::temp_dir(),
                initial: None,
                data_root: None,
                cancel: Arc::new(AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "sonnet", "displayName": "Sonnet"}],
                            "commands": []
                        }
                    }
                })
            )
            .await;

            // Start active turn on session "claude-main".
            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "hi".into()
                })
                .unwrap();
            let _user_msg = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "claude-main",
                    "commands": []
                })
            )
            .await;

            // Mid-turn control request with non-"success"/"error" subtype must fail rather than commit.
            sender
                .try_send(SessionCommand::SetMode {
                    mode: "plan".into()
                })
                .unwrap();
            let set_mode = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "pending",
                        "request_id": set_mode["request_id"]
                    }
                })
            )
            .await;

            // Foreign session_id frames must be ignored once active.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "session_id": "claude-foreign",
                    "message": {"id": "msg-f", "content": [{"type": "text", "text": "FOREIGN_LEAK"}]}
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "error_during_execution",
                    "session_id": "claude-foreign",
                    "is_error": true,
                    "result": "foreign failed"
                })
            )
            .await;

            // Matching active session result completes the turn cleanly.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "session_id": "claude-main",
                    "is_error": false,
                    "result": "ok"
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|ev| matches!(ev, SessionEvent::Finished { .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(recorded.iter().any(|ev| matches!(
            ev,
            SessionEvent::Failed {
                operation: "configure",
                ..
            }
        )));
        assert!(!recorded.iter().any(|ev| matches!(
            ev,
            SessionEvent::Configured { modes: Some(modes), .. } if modes.current_mode_id == "plan"
        )));
        assert!(!recorded.iter().any(|ev| matches!(
            ev,
            SessionEvent::Message { message, .. } if message.text.contains("FOREIGN_LEAK")
        )));
    });
}

#[test]
fn unactivated_draft_rejects_foreign_session_frames_before_activation() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(8);
        let events = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();

        let task = run(
            reader,
            writer,
            ClaudeSessionLaunch {
                directory,
                initial: None,
                data_root: None,
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
            },
            commands,
            |event| {
                events.lock().unwrap().push(event);
                Ok(())
            }
        );

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "control_response",
                    "response": {
                        "subtype": "success",
                        "request_id": init["request_id"],
                        "response": {
                            "models": [{"value": "default", "displayName": "Default"}],
                            "current_permission_mode": "default"
                        }
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::Prompt {
                    submission: 1,
                    text: "hello".into()
                })
                .unwrap();
            let first = _read_frame(&mut peer_reader).await;
            assert_eq!(first["type"], "user");

            // Record known_session_id = "sess-A" while draft is still unactivated.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "system",
                    "subtype": "init",
                    "session_id": "sess-A",
                    "tools": []
                })
            )
            .await;

            // Foreign session frame must be ignored rather than activating sess-A with sess-B content.
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "assistant",
                    "session_id": "sess-B",
                    "message": {"id": "msg-b", "content": [{"type": "text", "text": "CROSS_SESSION_LEAK"}]}
                })
            )
            .await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "session_id": "sess-A",
                    "is_error": false,
                    "result": "ok"
                })
            )
            .await;

            loop {
                async_io::Timer::after(Duration::from_millis(5)).await;
                if events
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|ev| matches!(ev, SessionEvent::Finished { .. }))
                {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let recorded = events.lock().unwrap();
        assert!(!recorded.iter().any(|ev| matches!(
            ev,
            SessionEvent::Message { message, .. } if message.text.contains("CROSS_SESSION_LEAK")
        )));
    });
}
