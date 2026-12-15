use super::*;
use crate::codex::open_connection;
use futures_lite::{future::block_on, io::Cursor};
use std::sync::Mutex;

#[test]
fn account_failure_distinguishes_remote_rejection_from_uncertain_transport() {
    block_on(async {
        let directory = std::env::temp_dir();
        for uncertain in [false, true] {
            let frames = [
                json!({"id":1,"result":{}}),
                if uncertain {
                    json!({"id":99,"result":{"account":null,"requiresOpenaiAuth":true}})
                } else {
                    json!({"id":2,"error":{"code":-32603,"message":"Account service unavailable"}})
                },
                json!({"id":3,"result":{"thread":{"id":"retained"},"cwd":directory,"model":"model-a","modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}}}),
                json!({"id":4,"result":{"data":[],"nextCursor":null}})
            ];
            let wire: Vec<u8> = frames
                .iter()
                .flat_map(|frame| {
                    let mut bytes = serde_json::to_vec(frame).unwrap();
                    bytes.push(b'\n');
                    bytes
                })
                .collect();
            let mut output = Vec::new();
            let (sender, commands) = futures_channel::mpsc::channel(2);
            drop(sender);
            let events = Mutex::new(Vec::new());
            let result = run_session(
                Cursor::new(wire),
                &mut output,
                directory.clone(),
                None,
                commands,
                |event| {
                    events.lock().unwrap().push(event);
                    Ok(())
                }
            )
            .await;
            if uncertain {
                assert!(result.is_err());
            }
            let events = events.lock().unwrap();
            assert!(matches!(
                events.first(),
                Some(SessionEvent::Account(Err(_)))
            ));
            assert_eq!(
                events
                    .iter()
                    .filter(|event| matches!(event, SessionEvent::Created(..)))
                    .count(),
                0
            );
            let requests: Vec<Value> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| serde_json::from_slice(line).unwrap())
                .collect();
            let methods: Vec<_> = requests
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect();
            assert_eq!(
                methods,
                if uncertain {
                    vec!["initialize", "initialized", "account/read"]
                } else {
                    vec![
                        "initialize",
                        "initialized",
                        "account/read",
                        "config/read",
                        "model/list",
                    ]
                }
            );
            assert_eq!(requests[2]["params"], json!({"refreshToken":false}));
            // Neither a remote error nor uncertain completion may silently retry authentication or send a prompt.
            assert!(
                !requests
                    .iter()
                    .any(|request| request["method"] == "turn/start")
            );
        }
    });
}

#[test]
fn missing_rollout_from_post_resume_reads_never_replaces_the_saved_conversation() {
    block_on(async {
        let locator = SessionLocator {
            session_id: "saved-thread".into(),
            directory: std::env::temp_dir()
        };
        let snapshot = json!({"thread":{"id":"saved-thread"},"cwd":locator.directory,"model":"model-a","modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}});
        let error = json!({"code":-32600,"message":"no rollout found for thread id saved-thread"});
        for history_failure in [false, true] {
            let mut frames = vec![json!({"id":1,"result":snapshot})];
            if history_failure {
                frames.push(json!({"id":2,"result":{"data":[],"nextCursor":null}}));
                frames.push(json!({"id":3,"error":error}));
            } else {
                frames.push(json!({"id":2,"error":error}));
            }
            let wire: Vec<u8> = frames
                .iter()
                .flat_map(|frame| {
                    let mut bytes = serde_json::to_vec(frame).unwrap();
                    bytes.push(b'\n');
                    bytes
                })
                .collect();
            let mut output = Vec::new();
            let mut connection = open_connection(
                Cursor::new(wire),
                &mut output,
                1_048_576.try_into().unwrap()
            );
            let events = Mutex::new(Vec::new());
            let result = _select(
                &mut connection,
                &mut 0,
                &|event| {
                    events.lock().unwrap().push(event);
                    Ok(())
                },
                Some(locator.clone()),
                locator.directory.clone()
            )
            .await;
            assert!(result.is_err());
            assert!(!events.lock().unwrap().iter().any(|event| matches!(
                event,
                SessionEvent::Created(..) | SessionEvent::CreationIncomplete { .. }
            )));
            let methods: Vec<String> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| {
                    serde_json::from_slice::<Value>(line).unwrap()["method"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect();
            assert_eq!(
                methods,
                if history_failure {
                    vec!["thread/resume", "model/list", "thread/turns/list"]
                } else {
                    vec!["thread/resume", "model/list"]
                }
            );
        }
    });
}

#[test]
fn acknowledged_creation_survives_later_setup_failure_without_becoming_ready() {
    block_on(async {
        let directory = std::env::temp_dir();
        let snapshot = json!({"thread":{"id":"created-once"},"cwd":directory,"model":"model-a","modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}});
        for invalid_settings in [false, true] {
            let mut snapshot = snapshot.clone();
            if invalid_settings {
                snapshot["sandbox"] = json!({"type":"unknown"});
            }
            let frames = [
                json!({"id":1,"result":snapshot}),
                json!({"id":2,"error":{"code":-32603,"message":"Model catalog unavailable"}})
            ];
            let wire: Vec<u8> = frames
                .iter()
                .flat_map(|frame| {
                    let mut bytes = serde_json::to_vec(frame).unwrap();
                    bytes.push(b'\n');
                    bytes
                })
                .collect();
            let mut output = Vec::new();
            let mut connection = open_connection(
                Cursor::new(wire),
                &mut output,
                1_048_576.try_into().unwrap()
            );
            let events = Mutex::new(Vec::new());
            let result = _select(
                &mut connection,
                &mut 0,
                &|event| {
                    events.lock().unwrap().push(event);
                    Ok(())
                },
                None,
                directory.clone()
            )
            .await;
            assert!(result.is_err());
            let events = events.lock().unwrap();
            assert_eq!(events.len(), 1);
            let SessionEvent::CreationIncomplete { locator, error } = &events[0] else {
                panic!()
            };
            assert_eq!(locator.session_id, "created-once");
            assert_eq!(locator.directory, directory);
            assert!(!error.is_empty());
            let methods: Vec<String> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| {
                    serde_json::from_slice::<Value>(line).unwrap()["method"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect();
            assert_eq!(
                methods,
                if invalid_settings {
                    vec!["thread/start"]
                } else {
                    vec!["thread/start", "model/list"]
                }
            );
        }
    });
}

#[test]
fn saved_selection_errors_are_returned_without_creating_a_replacement() {
    block_on(async {
        for message in [
            "no rollout found for thread id saved-thread",
            "Sign in required",
            "thread saved-thread already has an active writer"
        ] {
            let frame = json!({"id":1,"error":{"code":-32600,"message":message}});
            let mut wire = serde_json::to_vec(&frame).unwrap();
            wire.push(b'\n');
            let mut output = Vec::new();
            let mut connection = open_connection(
                Cursor::new(wire),
                &mut output,
                1_048_576.try_into().unwrap()
            );
            let result = _select(
                &mut connection,
                &mut 0,
                &|_| Ok(()),
                Some(SessionLocator {
                    session_id: "saved-thread".into(),
                    directory: std::env::temp_dir()
                }),
                std::env::temp_dir()
            )
            .await;
            assert_eq!(result.err().unwrap().to_string(), message);
            let requests: Vec<Value> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| serde_json::from_slice(line).unwrap())
                .collect();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0]["method"], "thread/resume");
        }
    });
}

#[test]
fn turn_completion_never_depends_on_settings_confirmation_or_compatibility_resume() {
    block_on(async {
        for live_notification in [true, false] {
            let snapshot = json!({"thread":{"id":"native-thread"}, "cwd":std::env::temp_dir(), "model":"model-a", "modelProvider":"openai", "approvalPolicy":"on-request", "approvalsReviewer":"user", "sandbox":{"type":"readOnly", "networkAccess":false}});
            let mut confirmed = snapshot.clone();
            confirmed["model"] = json!("model-b");
            confirmed["sandboxPolicy"] = confirmed["sandbox"].clone();
            let mut frames = vec![
                json!({"id":1,"result":snapshot}),
                json!({"id":2,"result":{"data":[{"model":"model-a","displayName":"Model A"},{"model":"model-b","displayName":"Model B"}],"nextCursor":null}}),
                json!({"id":3,"result":{"turn":{"id":"turn-1","status":"inProgress"}}}),
                json!({"method":"turn/completed","params":{"threadId":"native-thread","turn":{"id":"turn-1","status":"completed"}}}),
            ];
            if live_notification {
                frames.insert(3,json!({"method":"thread/settings/updated","params":{"threadId":"native-thread","threadSettings":confirmed}}));
            }
            let wire: Vec<u8> = frames
                .iter()
                .flat_map(|frame| {
                    let mut bytes = serde_json::to_vec(frame).unwrap();
                    bytes.push(b'\n');
                    bytes
                })
                .collect();
            let mut output = Vec::new();
            let mut connection = open_connection(
                Cursor::new(wire),
                &mut output,
                1_048_576.try_into().unwrap()
            );
            let collected = Mutex::new(Vec::new());
            let events = |event| {
                collected.lock().unwrap().push(event);
                Ok(())
            };
            let mut request = 0;
            let mut selected = _select(
                &mut connection,
                &mut request,
                &events,
                None,
                std::env::temp_dir()
            )
            .await
            .unwrap();
            selected
                .reconfigure(
                    &events,
                    SessionCommand::SetConfig {
                        config: "model".into(),
                        value: "model-b".into()
                    }
                )
                .unwrap();
            assert!(selected.settings.pending());
            assert!(matches!(
                collected.lock().unwrap().last(),
                Some(SessionEvent::Configured { pending: true, .. })
            ));
            let (_sender, mut input) = futures_channel::mpsc::channel(2);
            super::super::turn::run(
                &mut connection,
                &mut request,
                &mut input,
                &mut selected,
                1,
                "hello".into(),
                &events
            )
            .await
            .unwrap();
            assert_eq!(selected.settings.pending(), !live_notification);
            let events = collected.lock().unwrap();
            assert_eq!(
                events
                    .iter()
                    .any(|event| matches!(event, SessionEvent::Configured { pending: false, .. })),
                live_notification
            );
            assert!(matches!(
                events.last(),
                Some(SessionEvent::Finished { result: Ok(_), .. })
            ));
            let requests: Vec<Value> = output
                .split(|byte| *byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| serde_json::from_slice(line).unwrap())
                .collect();
            let methods: Vec<_> = requests
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect();
            assert_eq!(methods, vec!["thread/start", "model/list", "turn/start"]);
            assert_eq!(requests[2]["params"]["model"], "model-b");
            assert!(requests[2]["params"].get("sandboxPolicy").is_none());
        }
    });
}

#[test]
#[ignore = "Requires an explicitly selected installed Codex. Sends no prompts or model requests."]
fn installed_codex_loads_catalog_and_stages_controls_before_the_first_prompt() -> io::Result<()> {
    let executable = std::env::var_os("NANIKA_CODEX_CONTRACT_EXE")
        .ok_or_else(|| io::Error::other("Set NANIKA_CODEX_CONTRACT_EXE to the installed CLI."))?;
    let directory = std::env::temp_dir().join(format!(
        "nanika-codex-controls-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&directory)?;
    let directory = directory.canonicalize()?;
    let result = (|| -> io::Result<()> {
        let home = directory.join("codex-home");
        std::fs::create_dir(&home)?;
        let mut command = std::process::Command::new(executable);
        command
            .args(["app-server", "--stdio"])
            .current_dir(&directory)
            .env("CODEX_HOME", &home);
        let mut process = crate::session::AgentProcess::spawn(command)?;
        let (writer, reader) = process.take_stdio()?;
        let result = block_on(async {
            let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
            let mut request = 0;
            exchange(&mut connection, &mut request, "initialize", json!({"clientInfo":{"name":"nanika-controls-test","version":env!("CARGO_PKG_VERSION")},"capabilities":{}})).await?;
            connection.notify("initialized", None).await?;
            let events = |_| Ok(());
            let mut selected = _select(
                &mut connection,
                &mut request,
                &events,
                None,
                directory.clone()
            )
            .await?;
            let options = serde_json::to_value(&selected.settings.controls()?[0])?;
            let current = options["currentValue"]
                .as_str()
                .ok_or_else(|| io::Error::other("No current model."))?;
            let next = options["options"]
                .as_array()
                .and_then(|options| {
                    options.iter().find_map(|option| {
                        option["value"].as_str().filter(|value| *value != current)
                    })
                })
                .ok_or_else(|| io::Error::other("Native catalog has no alternative model."))?;
            selected.reconfigure(
                &events,
                SessionCommand::SetConfig {
                    config: "model".into(),
                    value: next.into()
                }
            )?;
            selected.reconfigure(
                &events,
                SessionCommand::SetMode {
                    mode: "read-only".into()
                }
            )?;
            selected.reconfigure(
                &events,
                SessionCommand::SetMode {
                    mode: "workspace-write".into()
                }
            )?;
            if !selected.settings.pending() {
                return Err(io::Error::other("First-message choices were not staged."));
            }
            Ok(())
        });
        process.close()?;
        result
    })();
    std::fs::remove_dir_all(&directory)?;
    result
}

#[test]
#[ignore = "Requires an explicit test-owned saved locator and installed Codex. Sends no prompts."]
fn installed_codex_releases_writer_ownership_before_another_connection_restores() -> io::Result<()>
{
    let path = std::env::var_os("NANIKA_CODEX_CONTRACT_LOCATOR").ok_or_else(|| {
        io::Error::other("Set NANIKA_CODEX_CONTRACT_LOCATOR to a test-owned saved address.")
    })?;
    let saved: crate::SavedProviderSession = serde_json::from_slice(&std::fs::read(path)?)?;
    saved.validate().map_err(io::Error::other)?;
    let spawn = || {
        let mut command = std::process::Command::new(&saved.executable);
        command
            .args(["app-server", "--stdio"])
            .current_dir(&saved.session.directory)
            .env("CODEX_HOME", &saved.data_root);
        crate::session::AgentProcess::spawn(command)
    };
    let mut first = spawn()?;
    let mut second = spawn()?;
    let result = block_on(async {
        let (writer, reader) = first.take_stdio()?;
        let mut owner = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        let (writer, reader) = second.take_stdio()?;
        let mut contender = open_connection(reader, writer, 1_048_576.try_into().unwrap());
        for connection in [&mut owner, &mut contender] {
            exchange(connection, &mut 0, "initialize", json!({"clientInfo":{"name":"nanika-writer-test","version":env!("CARGO_PKG_VERSION")},"capabilities":{}})).await?;
            connection.notify("initialized", None).await?;
        }
        let mut owner_request = 1;
        let mut contender_request = 1;
        let events = |_| Ok(());
        for _ in 0..3 {
            let selected = _select(
                &mut owner,
                &mut owner_request,
                &events,
                Some(saved.session.clone()),
                saved.session.directory.clone()
            )
            .await?;
            assert_eq!(selected.locator, saved.session);
        }
        let conflict = _select(
            &mut contender,
            &mut contender_request,
            &events,
            Some(saved.session.clone()),
            saved.session.directory.clone()
        )
        .await;
        let error = match conflict {
            Err(error) => error,
            Ok(_) => {
                return Err(io::Error::other(
                    "A competing connection acquired the live writer."
                ));
            }
        };
        assert!(_remote_error(&error));
        assert!(
            error.to_string().contains("already has an active writer"),
            "{error}"
        );
        // Release only the test-owned connection and process tree. Never remove native locks.
        drop(owner);
        first.close()?;
        let selected = _select(
            &mut contender,
            &mut contender_request,
            &events,
            Some(saved.session.clone()),
            saved.session.directory.clone()
        )
        .await?;
        assert_eq!(selected.locator, saved.session);
        Ok(())
    });
    let first_closed = first.close();
    let second_closed = second.close();
    result.and(first_closed).and(second_closed)
}

#[cfg(unix)]
#[test]
fn draft_waits_for_input_and_remote_errors_allow_explicit_retries_without_login_gates() {
    use futures_lite::{
        future::{race, zip},
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader}
    };
    use std::os::unix::net::UnixStream;
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let (sender, commands) = futures_channel::mpsc::channel(4);
        let sender = Mutex::new(sender);
        let observed = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();
        let events = |event| {
            let mut sender = sender.lock().unwrap();
            match &event {
                SessionEvent::DraftConfigured { config, .. } => {
                    let encoded = serde_json::to_value(&config[0]).unwrap();
                    if encoded["currentValue"] == "model-a" {
                        sender
                            .try_send(SessionCommand::SetConfig {
                                config: "model".into(),
                                value: "model-b".into()
                            })
                            .unwrap();
                    } else {
                        sender
                            .try_send(SessionCommand::Prompt {
                                submission: 1,
                                text: "first".into()
                            })
                            .unwrap();
                    }
                }
                SessionEvent::Finished { submission, result } => {
                    assert!(result.is_err());
                    if *submission < 3 {
                        sender
                            .try_send(SessionCommand::Prompt {
                                submission: submission + 1,
                                text: "retry".into()
                            })
                            .unwrap();
                    } else {
                        sender.close_channel();
                    }
                }
                _ => {}
            }
            observed.lock().unwrap().push(event);
            Ok(())
        };
        let task = run_session(reader, writer, directory.clone(), None, commands, events);
        let server = async {
            for method in [
                "initialize",
                "initialized",
                "account/read",
                "config/read",
                "model/list",
                "thread/start",
                "thread/start",
                "model/list",
                "turn/start",
                "turn/start"
            ] {
                let mut line = String::new();
                peer_reader.read_line(&mut line).await.unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["method"], method);
                if method == "initialized" {
                    continue;
                }
                let id = &request["id"];
                let response = match method {
                    "initialize" => json!({"id":id,"result":{}}),
                    "account/read" => {
                        json!({"id":id,"result":{"account":null,"requiresOpenaiAuth":true}})
                    }
                    "config/read" => json!({"id":id,"result":{"config":{"model":"model-a"}}}),
                    "thread/start"
                        if observed
                            .lock()
                            .unwrap()
                            .iter()
                            .all(|event| !matches!(event, SessionEvent::Finished { .. })) =>
                    {
                        assert_eq!(request["params"]["model"], "model-b");
                        json!({"id":id,"error":{"code":-32000,"message":"CLI creation rejected"}})
                    }
                    "thread/start" => {
                        json!({"id":id,"result":{"thread":{"id":"cli-owned"},"cwd":directory,"model":"model-a","modelProvider":"openai","approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{"type":"readOnly","networkAccess":false}}})
                    }
                    "model/list" => {
                        json!({"id":id,"result":{"data":[{"model":"model-a","displayName":"Model A"},{"model":"model-b","displayName":"Model B"}],"nextCursor":null}})
                    }
                    "turn/start" => {
                        assert_eq!(request["params"]["threadId"], "cli-owned");
                        json!({"id":id,"error":{"code":-32000,"message":"CLI requires login"}})
                    }
                    _ => unreachable!()
                };
                peer_writer
                    .write_all(format!("{response}\n").as_bytes())
                    .await
                    .unwrap();
            }
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("CLI bridge did not finish explicit retries")
        })
        .await;
        result.unwrap();
        let events = observed.lock().unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, SessionEvent::Created(..)))
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, SessionEvent::Finished { .. }))
                .count(),
            3
        );
    });
}

#[test]
#[ignore = "Requires an explicitly selected installed Codex. Reads configuration/catalog only; creates no thread."]
fn installed_codex_draft_reads_model_without_creating_a_thread() -> io::Result<()> {
    let executable = std::env::var_os("NANIKA_CODEX_CONTRACT_EXE")
        .ok_or_else(|| io::Error::other("Set NANIKA_CODEX_CONTRACT_EXE."))?;
    let directory = std::env::temp_dir().join(format!("nanika-draft-model-{}", std::process::id()));
    std::fs::create_dir(&directory)?;
    let result = (|| -> io::Result<()> {
        let mut command = std::process::Command::new(executable);
        command
            .args(["app-server", "--stdio"])
            .current_dir(&directory)
            .env("CODEX_HOME", &directory);
        let mut process = crate::session::AgentProcess::spawn(command)?;
        let (writer, reader) = process.take_stdio()?;
        let result = block_on(async {
            let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
            let mut request = 0;
            exchange(&mut connection, &mut request, "initialize", json!({"clientInfo":{"name":"nanika-draft-test","version":env!("CARGO_PKG_VERSION")},"capabilities":{}})).await?;
            connection.notify("initialized", None).await?;
            let mut draft = super::super::codex_draft::CodexDraft::load(
                &mut connection,
                &mut request,
                &directory
            )
            .await?;
            let options = serde_json::to_value(&draft.controls()?[0])?;
            assert!(!draft.model.is_empty());
            let alternative = options["options"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|option| {
                    option["value"]
                        .as_str()
                        .filter(|value| *value != draft.model)
                })
                .ok_or_else(|| {
                    io::Error::other("No alternative model in installed CLI catalog.")
                })?;
            draft.choose("model", alternative)?;
            assert_eq!(
                serde_json::to_value(&draft.controls()?[0])?["currentValue"],
                alternative
            );
            Ok(())
        });
        result.and(process.close())
    })();
    let cleanup = std::fs::remove_dir_all(&directory);
    result.and(cleanup)
}

#[test]
#[ignore = "Requires an explicitly selected installed Codex. Creates and renames a thread in isolated temporary storage without sending a prompt."]
fn installed_codex_renames_before_first_prompt() -> io::Result<()> {
    let executable = std::env::var_os("NANIKA_CODEX_CONTRACT_EXE")
        .ok_or_else(|| io::Error::other("Set NANIKA_CODEX_CONTRACT_EXE."))?;
    let directory =
        std::env::temp_dir().join(format!("nanika-rename-contract-{}", std::process::id()));
    std::fs::create_dir(&directory)?;
    let result = (|| -> io::Result<()> {
        let mut command = std::process::Command::new(executable);
        command
            .args(["app-server", "--stdio"])
            .current_dir(&directory)
            .env("CODEX_HOME", &directory);
        let mut process = crate::session::AgentProcess::spawn(command)?;
        let (writer, reader) = process.take_stdio()?;
        let (mut sender, commands) = futures_channel::mpsc::channel(2);
        sender
            .try_send(SessionCommand::Rename {
                submission: 1,
                title: "Rename before first prompt".into()
            })
            .unwrap();
        let sender = Mutex::new(sender);
        let outcome = Mutex::new(None);
        let created = Mutex::new(None);
        let result = block_on(run_session(
            reader,
            writer,
            directory.clone(),
            None,
            commands,
            |event| {
                match event {
                    SessionEvent::Created(session, ..) => {
                        *created.lock().unwrap() = Some(session.session_id.to_string());
                    }
                    SessionEvent::Renamed { result, .. } => {
                        *outcome.lock().unwrap() = Some(result);
                        sender.lock().unwrap().close_channel();
                    }
                    _ => {}
                }
                Ok(())
            }
        ));
        let closed = process.close();
        result?;
        closed?;
        let id = created
            .into_inner()
            .unwrap()
            .expect("native thread created");
        outcome
            .into_inner()
            .unwrap()
            .ok_or_else(|| io::Error::other("No rename acknowledgement"))??;
        let mut command =
            std::process::Command::new(std::env::var_os("NANIKA_CODEX_CONTRACT_EXE").unwrap());
        command
            .args(["app-server", "--stdio"])
            .current_dir(&directory)
            .env("CODEX_HOME", &directory);
        let mut reopened = crate::session::AgentProcess::spawn(command)?;
        let (writer, reader) = reopened.take_stdio()?;
        let result = block_on(async {
            let mut connection = open_connection(reader, writer, 1_048_576.try_into().unwrap());
            let mut request = 0;
            exchange(&mut connection, &mut request, "initialize", json!({"clientInfo":{"name":"nanika-rename-test","version":env!("CARGO_PKG_VERSION")},"capabilities":{}})).await?;
            connection.notify("initialized", None).await?;
            let restored = exchange(
                &mut connection,
                &mut request,
                "thread/resume",
                json!({"threadId":id})
            )
            .await?;
            assert_eq!(restored["thread"]["id"], id);
            assert_eq!(restored["thread"]["name"], "Rename before first prompt");
            Ok(())
        });
        result.and(reopened.close())
    })();
    let cleanup = std::fs::remove_dir_all(&directory);
    result.and(cleanup)
}

#[test]
fn unscoped_name_notification_in_a_draft_does_not_panic() {
    block_on(async {
        let wire = [
            json!({"id":1,"result":{}}),
            json!({"id":2,"result":{"account":null,"requiresOpenaiAuth":false}}),
            json!({"id":3,"result":{"config":{"model":"model-a"}}}),
            json!({"id":4,"result":{"data":[],"nextCursor":null}}),
            json!({"method":"thread/name/updated","params":{"threadName":"unscoped"}})
        ]
        .into_iter()
        .flat_map(|frame| {
            let mut bytes = serde_json::to_vec(&frame).unwrap();
            bytes.push(b'\n');
            bytes
        })
        .collect::<Vec<_>>();
        let (sender, commands) = futures_channel::mpsc::channel(2);
        let mut output = Vec::new();
        // Keep the command stream open so the fixture consumes the notification and EOF.
        let result = run_session(
            Cursor::new(wire),
            &mut output,
            std::env::temp_dir(),
            None,
            commands,
            |_| Ok(())
        )
        .await;
        drop(sender);
        assert!(result.is_err());
    });
}

#[cfg(unix)]
#[test]
fn settings_notifications_are_processed_after_completion_and_inside_control_replies() {
    use futures_lite::{
        future::{race, zip},
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader}
    };
    use std::os::unix::net::UnixStream;
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let (sender, commands) = futures_channel::mpsc::channel(4);
        let sender = Mutex::new(sender);
        let observed = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();
        let events = |event| {
            let mut sender = sender.lock().unwrap();
            match &event {
                SessionEvent::DraftConfigured { .. } => sender
                    .try_send(SessionCommand::Prompt {
                        submission: 1,
                        text: "hello".into()
                    })
                    .unwrap(),
                SessionEvent::Configured { config, .. }
                    if config
                        .iter()
                        .any(|c| c.id == "model" && c.current_value == "model-b") =>
                {
                    sender
                        .try_send(SessionCommand::Rename {
                            submission: 2,
                            title: "renamed".into()
                        })
                        .unwrap();
                }
                SessionEvent::Renamed { result: Ok(()), .. } => sender.close_channel(),
                _ => {}
            }
            observed.lock().unwrap().push(event);
            Ok(())
        };
        let task = run_session(reader, writer, directory.clone(), None, commands, events);
        let server = async {
            let snapshot = json!({"thread":{"id":"native"}, "cwd":directory,"model":"model-a","modelProvider":"openai","sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user"});
            for method in [
                "initialize",
                "initialized",
                "account/read",
                "config/read",
                "model/list",
                "thread/start",
                "model/list",
                "turn/start",
                "thread/name/set"
            ] {
                let mut line = String::new();
                peer_reader.read_line(&mut line).await.unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["method"], method);
                if method == "initialized" {
                    continue;
                }
                if method == "thread/name/set" {
                    let mut settings = snapshot.clone();
                    settings["model"] = json!("model-c");
                    settings["sandboxPolicy"] = settings["sandbox"].clone();
                    peer_writer.write_all(format!("{}\n",json!({"method":"thread/settings/updated","params":{"threadId":"native","threadSettings":settings}})).as_bytes()).await.unwrap();
                }
                let result = match method {
                    "initialize" | "thread/name/set" => json!({}),
                    "account/read" => json!({"account":null,"requiresOpenaiAuth":false}),
                    "config/read" => json!({"config":{"model":"model-a"}}),
                    "model/list" => {
                        json!({"data":[{"model":"model-a","displayName":"A"},{"model":"model-b","displayName":"B"},{"model":"model-c","displayName":"C"}],"nextCursor":null})
                    }
                    "thread/start" => snapshot.clone(),
                    "turn/start" => json!({"turn":{"id":"turn-1","status":"completed"}}),
                    _ => unreachable!()
                };
                peer_writer
                    .write_all(
                        format!("{}\n", json!({"id":request["id"],"result":result})).as_bytes()
                    )
                    .await
                    .unwrap();
                if method == "turn/start" {
                    let mut settings = snapshot.clone();
                    settings["model"] = json!("model-b");
                    settings["sandboxPolicy"] = settings["sandbox"].clone();
                    peer_writer.write_all(format!("{}\n",json!({"method":"thread/settings/updated","params":{"threadId":"native","threadSettings":settings}})).as_bytes()).await.unwrap();
                }
            }
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("late native notifications stopped making progress");
        })
        .await;
        result.unwrap();
        let events = observed.lock().unwrap();
        let finished = events
            .iter()
            .position(|event| matches!(event, SessionEvent::Finished { result: Ok(_), .. }))
            .unwrap();
        let idle = events.iter().position(|event| matches!(event, SessionEvent::Configured { config, .. } if config.iter().any(|c| c.id == "model" && c.current_value == "model-b"))).unwrap();
        let during_control = events.iter().position(|event| matches!(event, SessionEvent::Configured { config, .. } if config.iter().any(|c| c.id == "model" && c.current_value == "model-c"))).unwrap();
        assert!(finished < idle && idle < during_control);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, SessionEvent::Failed { .. }))
        );
    });
}

#[cfg(unix)]
#[test]
fn navigation_and_history_commands_are_rejected_by_session_transport() {
    use futures_lite::{
        future::race,
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader}
    };
    use std::os::unix::net::UnixStream;
    use std::sync::Mutex;

    block_on(async {
        let directory = std::env::temp_dir();
        for rejected in [
            SessionCommand::New,
            SessionCommand::Load {
                session: "thread-1".into(),
                directory: directory.clone()
            },
            SessionCommand::History {
                query: String::new(),
                cursor: None
            }
        ] {
            let (client, peer) = UnixStream::pair().unwrap();
            let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
            let writer = async_io::Async::new(client).unwrap();
            let mut peer_reader =
                BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
            let mut peer_writer = async_io::Async::new(peer).unwrap();
            let (sender, commands) = futures_channel::mpsc::channel(4);
            let sender = Mutex::new(sender);
            let sent = Mutex::new(Some(rejected));
            let events = |event| {
                if let SessionEvent::DraftConfigured { .. } = event
                    && let Some(cmd) = sent.lock().unwrap().take()
                {
                    sender.lock().unwrap().try_send(cmd).unwrap();
                }
                Ok(())
            };
            let task = run_session(reader, writer, directory.clone(), None, commands, events);
            let server = async {
                for method in [
                    "initialize",
                    "initialized",
                    "account/read",
                    "config/read",
                    "model/list"
                ] {
                    let mut line = String::new();
                    peer_reader.read_line(&mut line).await.unwrap();
                    let request: Value = serde_json::from_str(&line).unwrap();
                    assert_eq!(request["method"], method);
                    if method == "initialized" {
                        continue;
                    }
                    let result = match method {
                        "initialize" => json!({}),
                        "account/read" => json!({"account":null,"requiresOpenaiAuth":false}),
                        "config/read" => json!({"config":{"model":"model-a"}}),
                        "model/list" => {
                            json!({"data":[{"model":"model-a","displayName":"A"}],"nextCursor":null})
                        }
                        _ => unreachable!()
                    };
                    peer_writer
                        .write_all(
                            format!("{}\n", json!({"id":request["id"],"result":result})).as_bytes()
                        )
                        .await
                        .unwrap();
                }
                std::future::pending::<io::Result<()>>().await
            };
            let error = race(task, server).await.unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("Navigation or history command sent to session transport"),
                "{error}"
            );
        }
    });
}

#[cfg(unix)]
#[test]
fn draft_stages_effort_and_sends_it_on_first_turn_start() {
    use futures_lite::{
        future::{race, zip},
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader}
    };
    use std::os::unix::net::UnixStream;
    block_on(async {
        let (client, peer) = UnixStream::pair().unwrap();
        let reader = async_io::Async::new(client.try_clone().unwrap()).unwrap();
        let writer = async_io::Async::new(client).unwrap();
        let mut peer_reader =
            BufReader::new(async_io::Async::new(peer.try_clone().unwrap()).unwrap());
        let mut peer_writer = async_io::Async::new(peer).unwrap();
        let (sender, commands) = futures_channel::mpsc::channel(8);
        let sender = Mutex::new(sender);
        let observed = Mutex::new(Vec::new());
        let directory = std::env::temp_dir();
        let stage = Mutex::new(0u8);
        let events = |event| {
            let mut sender = sender.lock().unwrap();
            match &event {
                SessionEvent::DraftConfigured { config, .. } => {
                    let mut step = stage.lock().unwrap();
                    if *step == 0 {
                        *step = 1;
                        assert_eq!(config.len(), 2);
                        assert_eq!(config[1].id, "effort");
                        assert_eq!(config[1].current_value, "medium");
                        sender
                            .try_send(SessionCommand::SetConfig {
                                config: "effort".into(),
                                value: "high".into()
                            })
                            .unwrap();
                    } else if *step == 1 {
                        *step = 2;
                        assert_eq!(config[1].current_value, "high");
                        sender
                            .try_send(SessionCommand::Prompt {
                                submission: 1,
                                text: "hello".into()
                            })
                            .unwrap();
                    }
                }
                SessionEvent::Finished { result: Ok(_), .. } => sender.close_channel(),
                _ => {}
            }
            observed.lock().unwrap().push(event);
            Ok(())
        };
        let task = run_session(reader, writer, directory.clone(), None, commands, events);
        let mut seen_turn_start = None;
        let server = async {
            let snapshot = json!({"thread":{"id":"native"}, "cwd":directory,"model":"model-a","modelProvider":"openai","reasoningEffort":"medium","sandbox":{"type":"workspaceWrite","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user"});
            for method in [
                "initialize",
                "initialized",
                "account/read",
                "config/read",
                "model/list",
                "thread/start",
                "model/list",
                "turn/start"
            ] {
                let mut line = String::new();
                peer_reader.read_line(&mut line).await.unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["method"], method);
                if method == "initialized" {
                    continue;
                }
                if method == "turn/start" {
                    seen_turn_start = Some(request["params"].clone());
                }
                let result = match method {
                    "initialize" => json!({}),
                    "account/read" => json!({"account":null,"requiresOpenaiAuth":false}),
                    "config/read" => {
                        json!({"config":{"model":"model-a","model_reasoning_effort":"medium"}})
                    }
                    "model/list" => json!({
                        "data":[{
                            "model":"model-a",
                            "displayName":"Model A",
                            "defaultReasoningEffort":"medium",
                            "supportedReasoningEfforts":[
                                {"reasoningEffort":"low","description":"Fast"},
                                {"reasoningEffort":"medium","description":"Balanced"},
                                {"reasoningEffort":"high","description":"Deep"}
                            ]
                        }],
                        "nextCursor":null
                    }),
                    "thread/start" => snapshot.clone(),
                    "turn/start" => json!({"turn":{"id":"turn-1","status":"completed"}}),
                    _ => unreachable!()
                };
                peer_writer
                    .write_all(
                        format!("{}\n", json!({"id":request["id"],"result":result})).as_bytes()
                    )
                    .await
                    .unwrap();
            }
        };
        let (result, ()) = race(zip(task, server), async {
            async_io::Timer::after(Duration::from_secs(3)).await;
            panic!("codex draft effort test timed out");
        })
        .await;
        result.unwrap();
        let params = seen_turn_start.expect("turn/start params");
        assert_eq!(params["effort"], "high");
    });
}
