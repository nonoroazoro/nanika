use super::ChatProcess;
use nanika_protocol::{Message, PROTOCOL_NAME};

#[test]
fn explicit_new_after_failed_startup_creates_without_replaying_the_saved_locator() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    let mut saved = process._selected.clone().unwrap();
    saved.session.session_id = "missing-rollout".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert_eq!(
        process.take_session_start().unwrap().2,
        Some(saved.session.clone())
    );
    process.session_closed(Some("no rollout found for thread id missing-rollout"));
    let nanika_protocol::View::Conversation { conversation } =
        process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "new" && action.enabled)
    );
    assert!(_send_enabled(&process));
    process
        ._conversation
        .as_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::ActionInvoked {
            binding: conversation.binding,
            submission_id: 1.try_into().unwrap(),
            action_id: "new".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    assert!(process.take_session_command().is_none());
    assert!(process.take_session_start().is_none());
    assert!(
        process
            ._selected
            .as_ref()
            .unwrap()
            .session
            .session_id
            .is_empty()
    );
    assert_eq!(
        process
            ._conversation
            .as_ref()
            .unwrap()
            .context
            .directory
            .as_ref(),
        Some(&saved.session.directory)
    );
    assert!(_send_enabled(&process));
}

#[test]
fn incomplete_creation_does_not_save_an_unpersisted_native_thread() {
    let mut process = _ready_codex();
    let previous = process._state.saved.clone();
    process.session_event(
        nanika_extension_chat::session::SessionEvent::CreationIncomplete {
            locator: nanika_extension_chat::session::SessionLocator {
                session_id: "unpersisted".into(),
                directory: std::env::temp_dir()
            },
            error: "Model catalog unavailable".into()
        }
    );
    assert!(process.take_state_request().is_none());
    assert_eq!(process._state.saved, previous);
    assert!(_send_enabled(&process));
}

#[test]
fn startup_failure_reconnects_the_saved_native_id_instead_of_creating_a_conversation() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    let mut saved = process._selected.clone().unwrap();
    saved.session.session_id = "saved-before-startup-failure".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert_eq!(
        process.take_session_start().unwrap().2,
        Some(saved.session.clone())
    );
    process.session_disconnected("Connection reset before restore confirmation.");
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 1);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert_eq!(process.take_session_start().unwrap().2, Some(saved.session));
    assert!(process.take_session_command().is_none());
}

#[test]
fn unavailable_replacement_preserves_input_authority_content_and_saved_locator() {
    let mut process = _ready_codex();
    let saved = process._state.saved.clone();
    process._conversation.as_mut().unwrap().connection_changed = true;
    process
        ._conversation
        .as_mut()
        .unwrap()
        .failed("connection reset by peer");
    process._providers.installations.clear();
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 2);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert_eq!(after.transcript.count, before.transcript.count + 1);
    assert_eq!(
        _transcript_messages(&process).last().unwrap().role,
        nanika_protocol::ConversationMessageRole::System
    );
    assert!(matches!(
        after.operation.unwrap().state,
        nanika_protocol::ConversationOperationState::Failed { .. }
    ));
    assert_eq!(process._state.saved, saved);
    assert!(!process.take_session_close());
    assert!(process.take_session_start().is_none());
    assert!(process.take_state_request().is_none());
    assert!(_send_enabled(&process));
    assert!(!process._has_background_work());
}

#[test]
fn in_place_replacement_preserves_binding_and_waits_for_the_old_worker_to_close() {
    let mut process = _ready_codex();
    let saved = process._state.saved.clone().unwrap();
    process._conversation.as_mut().unwrap().connection_changed = true;
    process
        ._conversation
        .as_mut()
        .unwrap()
        .failed("connection reset by peer");
    let revision = process._conversation.as_ref().unwrap().revision;
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 2);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        revision: next,
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert!(next > revision);
    assert!(process.take_session_close());
    assert!(process.take_state_request().is_none());
    assert!(process.take_session_start().is_none());
    process.session_closed(None);
    assert_eq!(process.take_session_start().unwrap().2, Some(saved.session));
    assert!(process.take_session_command().is_none());
}

#[test]
fn failed_worker_cleanup_does_not_start_a_competing_writer_or_discard_the_saved_session() {
    let mut process = _ready_codex();
    let saved = process._state.saved.clone().unwrap();
    process._conversation.as_mut().unwrap().connection_changed = true;
    process
        ._conversation
        .as_mut()
        .unwrap()
        .failed("connection reset by peer");
    let before = process._conversation.as_ref().unwrap().publication();
    _recover(&mut process, 2);
    assert!(process.take_session_close());
    assert!(process.take_state_request().is_none());
    assert!(process.take_session_start().is_none());
    process.session_closed(Some("agent process tree cleanup timed out"));
    assert!(process.take_session_start().is_none());
    assert!(process.take_session_command().is_none());
    assert!(_send_enabled(&process));
    assert_eq!(
        process._state.saved.as_ref().unwrap().session,
        saved.session
    );
    let nanika_protocol::View::Conversation {
        conversation: before
    } = before
    else {
        panic!()
    };
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(before.binding, after.binding);
    assert!(after.transcript.count >= before.transcript.count);
    assert_eq!(
        _transcript_messages(&process).last().unwrap().role,
        nanika_protocol::ConversationMessageRole::System
    );
}

#[test]
fn accepted_work_notices_survive_hidden_views_and_settle_without_navigation() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_extension_chat::{ProviderSessionSnapshot, ProviderTurnOutcome};
    use nanika_protocol::ConversationEvent;
    let mut process = ChatProcess::default();
    let mut conversation = crate::chat_conversation::ChatConversation::default();
    conversation.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Run a task".into()
        })
        .unwrap();
    process._conversation = Some(conversation);
    assert_eq!(
        process.work_notice(),
        Some(Message::BackgroundWorkChanged { active: true })
    );
    process._conversation.as_mut().unwrap().open = false;
    assert!(process.work_notice().is_none());
    assert!(process.notice().is_none());
    process.session_event(SessionEvent::Finished {
        submission: 1,
        result: Ok(ProviderTurnOutcome::Completed)
    });
    assert_eq!(
        process.work_notice(),
        Some(Message::BackgroundWorkChanged { active: false })
    );
    assert!(process.work_notice().is_none());
    assert!(process.notice().is_none());
}

#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn changed_provider_settings_suspend_old_connection_and_restoring_them_keeps_it() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_extension_chat::{ChatConfig, Provider};
    let original = configuration::configuration();
    let config = ChatConfig::from_configuration(&original).unwrap();
    let mut process = ChatProcess {
        _connection_settings: config
            .providers
            .iter()
            .find(|provider| provider.provider == Provider::Codex)
            .cloned(),
        _configuration: Some(config),
        ..Default::default()
    };
    let mut conversation = crate::chat_conversation::ChatConversation::default();
    conversation.receive(SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "retained"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    process._conversation = Some(conversation);
    assert!(_send_enabled(&process));
    let mut changed = original.clone().into_values();
    changed.insert("chat.codex.enabled".into(), false.into());
    assert!(matches!(
        process.handle(Message::ConfigurationChanged {
            request_id: "disable".into(),
            configuration: nanika_protocol::ExtensionConfiguration::new(changed)
        }),
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(_send_enabled(&process));
    assert!(!process.take_session_close());
    assert!(process._session_start.is_none());
    assert!(matches!(
        process.handle(Message::ConfigurationChanged {
            request_id: "restore".into(),
            configuration: original
        }),
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(_send_enabled(&process));
    assert!(!process.take_session_close());
}

#[test]
fn replacement_waits_for_terminal_event_and_ignores_old_worker_updates() {
    use nanika_extension_chat::session::SessionEvent;
    let mut process = ChatProcess {
        _restarting: true,
        _conversation: Some(Default::default()),
        ..Default::default()
    };
    let revision = process._conversation.as_ref().unwrap().revision;
    assert!(process.work_notice().is_none());
    process.session_event(SessionEvent::Failed {
        operation: "old-worker",
        error: "late failure".into()
    });
    assert_eq!(process._conversation.as_ref().unwrap().revision, revision);
    process.session_closed(None);
    assert!(!process._worker_running);
    assert!(!process._restarting);
    assert_eq!(process._conversation.as_ref().unwrap().revision, revision);
}

#[test]
fn rejected_configuration_preserves_the_last_complete_snapshot() {
    let mut process = ChatProcess::default();
    assert!(matches!(
        process.handle(Message::Initialize {
            request_id: "init".into(),
            protocol: PROTOCOL_NAME.into(),
            configuration: configuration::configuration()
        }),
        Some(Message::Initialized { .. })
    ));
    let original = process._configuration.clone();
    assert!(matches!(process.handle(Message::ConfigurationChanged {
        request_id: "bad".into(), configuration: Default::default()
    }), Some(Message::Error { request_id: Some(id), .. }) if id == "bad"));
    assert_eq!(process._configuration, original);
    let mut values = configuration::configuration().into_values();
    values.insert("chat.grok.enabled".into(), false.into());
    assert!(matches!(process.handle(Message::ConfigurationChanged {
        request_id: "good".into(), configuration: nanika_protocol::ExtensionConfiguration::new(values)
    }), Some(Message::ConfigurationApplied { request_id }) if request_id == "good"));
    assert!(
        !process
            ._configuration
            .unwrap()
            .providers
            .iter()
            .find(|provider| provider.provider == nanika_extension_chat::Provider::Grok)
            .unwrap()
            .enabled
    );
}

#[test]
fn protocol_admission_and_reinitialization_fail_explicitly_without_state_loss() {
    let mut process = ChatProcess::default();
    assert!(
        matches!(process.handle(Message::Refresh { request_id: "early".into(), generation: 1 }),
        Some(Message::Error { error, .. }) if error.code == "not_initialized")
    );
    for protocol in ["unsupported", PROTOCOL_NAME, PROTOCOL_NAME] {
        let response = process
            .handle(Message::Initialize {
                request_id: "init".into(),
                protocol: protocol.into(),
                configuration: configuration::configuration()
            })
            .unwrap();
        match (protocol, response) {
            ("unsupported", Message::Error { error, .. }) => {
                assert_eq!(error.code, "unsupported_protocol")
            }
            (_, Message::Initialized { .. }) => assert!(process._configuration.is_some()),
            (_, Message::Error { error, .. }) => assert_eq!(error.code, "already_initialized"),
            _ => panic!("unexpected initialization reply")
        }
    }
    assert!(matches!(process.handle(Message::Invoke {
        request_id: "unavailable".into(), generation: 1, entry_id: "chat".into(), action_id: "send".into()
    }), Some(Message::Error { request_id: Some(id), error }) if id == "unavailable" && error.code == "unsupported_message"));
}

#[test]
fn configuration_replacement_discards_old_results_but_rejection_preserves_active_scan() {
    let mut process = _opened();
    assert!(process.take_discovery_request().is_some());
    process.started(1);
    process.handle(Message::ConfigurationChanged {
        request_id: "invalid".into(),
        configuration: Default::default()
    });
    assert_eq!(process._ticket, Some(1));
    process.handle(Message::ConfigurationChanged {
        request_id: "replace".into(),
        configuration: configuration::configuration()
    });
    assert!(process.take_discovery_request().is_some());
    process.started(2);
    let revision = process._providers.revision;
    process.complete(1, Err(std::io::Error::other("obsolete")));
    assert_eq!(process._providers.revision, revision);
    assert!(process._providers.scanning);
    process.complete(2, Ok(Vec::new()));
    assert!(!process._providers.scanning);
    assert!(!process._providers.failure);
    assert!(matches!(
        process.notice(),
        Some(Message::ViewsChanged { .. })
    ));
    assert!(process.notice().is_none());
}

#[test]
fn closing_presentation_keeps_scan_authority_without_publishing_hidden_updates() {
    let mut process = _opened();
    process.take_discovery_request().unwrap();
    process.started(1);
    assert!(matches!(
        process.handle(Message::ViewClose {
            request_id: "close".into(),
            view_id: "providers".into()
        }),
        Some(Message::ViewClosed { .. })
    ));
    assert_eq!(process._ticket, Some(1));
    process.complete(
        1,
        Ok(vec![nanika_extension_chat::ProviderInstallation {
            provider: nanika_extension_chat::Provider::Codex,
            executable: None,
            detection: nanika_extension_chat::ProviderDetection::Disabled
        }])
    );
    assert_eq!(process._providers.installations.len(), 1);
    assert!(!process._providers.scanning);
    assert!(process.notice().is_none());
}

#[test]
fn changed_provider_content_rejects_old_collection_events_and_empty_ranges_remain_valid() {
    use nanika_protocol::{View, ViewEvent};
    let mut process = _opened();
    let View::List { list: old } = process._providers.publication() else {
        panic!()
    };
    process.started(1);
    process.complete(1, Ok(Vec::new()));
    assert!(!process._event(ViewEvent::SelectionChanged {
        collection_id: old.collection_id,
        index: 0
    }));
    assert!(process._event(ViewEvent::SearchChanged {
        text: "no matching provider".into(),
        minimum_items: 1.try_into().unwrap()
    }));
    let view = process._providers.publication();
    view.validate().unwrap();
    let View::List { list } = &view else { panic!() };
    assert_eq!(list.total(), 0);
    let event = ViewEvent::ListRangeChanged {
        collection_id: list.collection_id.clone(),
        offset: 0,
        count: 10.try_into().unwrap()
    };
    assert!(process._event(event.clone()));
    event.validate_response(Some(&view)).unwrap();
}

fn _opened() -> ChatProcess {
    let mut process = ChatProcess::default();
    process.handle(Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: configuration::configuration()
    });
    assert!(
        process
            .handle(Message::Invoke {
                request_id: "open".into(),
                generation: 1,
                entry_id: "chat".into(),
                action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
            })
            .is_none()
    );
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let Some(Message::Result {
        effect: nanika_protocol::NavigationEffect::Push { view, .. },
        ..
    }) = process.take_invocation_result()
    else {
        panic!("Chat entry must open its provider view")
    };
    view.validate().unwrap();
    process
}

#[test]
fn history_uses_a_child_route_and_closing_it_preserves_the_native_conversation() {
    let mut process = ChatProcess::default();
    process.handle(Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: configuration::configuration()
    });
    let mut conversation = crate::chat_conversation::ChatConversation::default();
    conversation.receive(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "native"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    let revision = conversation.revision;
    process._conversation = Some(conversation);
    let mut response = process
        .handle(Message::ViewEvent {
            request_id: "history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: "codex-conversation".into(),
                    submission_id: 1.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        })
        .unwrap();
    process.refresh_conversation_reply(&mut response);
    let Message::ViewUpdated {
        revision: response_revision,
        effect:
            nanika_protocol::NavigationEffect::Push {
                ref view_id,
                revision: child_revision,
                ..
            },
        view: Some(nanika_protocol::View::Conversation { .. }),
        ..
    } = response
    else {
        panic!("expected history push with updated parent conversation")
    };
    assert_eq!(view_id, "history");
    assert!(response_revision > revision);
    assert_eq!(child_revision, response_revision);
    process._conversation.as_mut().unwrap().commands.pop_front();
    process.session_event(nanika_extension_chat::session::SessionEvent::History(Ok(
        Box::new(nanika_extension_chat::ProviderHistoryPage::new(vec![]))
    )));
    process.handle(Message::ViewClose {
        request_id: "escape".into(),
        view_id: "history".into()
    });
    // The retained parent can receive input before its resumed publication arrives.
    let response = process
        .handle(Message::ViewEvent {
            request_id: "history-again".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: response_revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: "codex-conversation".into(),
                    submission_id: 2.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        })
        .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Push { .. },
            view: Some(nanika_protocol::View::Conversation { .. }),
            ..
        }
    ));
    process._conversation.as_mut().unwrap().commands.pop_front();
    process.session_event(nanika_extension_chat::session::SessionEvent::History(Ok(
        Box::new(
            serde_json::from_value(serde_json::json!({
                "sessions": [{"sessionId": "restored", "cwd": "/tmp", "title": "Restored"}]
            }))
            .unwrap()
        )
    )));
    let conversation = process._conversation.as_ref().unwrap();
    let history_revision = conversation.revision;
    let nanika_protocol::View::List { list } = conversation.publication() else {
        panic!()
    };
    let item = list.sections[0].items[0].id.clone();
    let response = process
        .handle(Message::ViewEvent {
            request_id: "load".into(),
            generation: 1,
            view_id: "history".into(),
            revision: history_revision,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some(item),
                action_id: "load".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        })
        .unwrap();
    assert!(matches!(response, Message::ViewUpdated {
        revision, effect: nanika_protocol::NavigationEffect::Promote { ref view_id }, view: None, ..
    } if revision == history_revision && view_id == "conversation"));
    process.session_event(nanika_extension_chat::session::SessionEvent::Loading {
        session: "restored".into()
    });
    process.session_event(nanika_extension_chat::session::SessionEvent::Loaded {
        metadata: Vec::new(),
        directory: std::env::temp_dir(),
        session: "restored".into(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    let response = process
        .handle(Message::ViewEvent {
            request_id: "restored".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Invalidated
        })
        .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::None,
            view: Some(nanika_protocol::View::Conversation { .. }),
            ..
        }
    ));
    process.handle(Message::ViewClose {
        request_id: "back".into(),
        view_id: "history".into()
    });
    let conversation = process._conversation.as_ref().unwrap();
    assert!(conversation.open);
    assert!(conversation.child_view().is_none());
    assert!(matches!(
        conversation.publication(),
        nanika_protocol::View::Conversation { .. }
    ));
}

#[test]
fn repeated_refreshes_advance_publications_after_native_updates_have_settled() {
    let mut process = ChatProcess {
        _conversation: Some(Default::default()),
        ..Default::default()
    };
    for event in [
        nanika_protocol::ViewEvent::Invalidated,
        nanika_protocol::ViewEvent::Invalidated,
        nanika_protocol::ViewEvent::Resumed
    ] {
        let revision = process._conversation.as_ref().unwrap().revision;
        let mut response = process
            ._conversation_event("refresh".into(), 1, revision, "conversation", event)
            .unwrap();
        process.refresh_conversation_reply(&mut response);
        assert!(matches!(response, Message::ViewUpdated {
            revision: next, effect: nanika_protocol::NavigationEffect::None, view: Some(_), ..
        } if next > revision));
    }
}

#[test]
fn startup_waits_for_state_and_restores_saved_native_directory() {
    // A deleted new-session preference must not block an existing native workspace.
    let missing =
        std::env::temp_dir().join(format!("nanika-missing-directory-{}", std::process::id()));
    assert!(!missing.exists());
    let mut process = _codex_open_in(missing);
    assert!(process.take_session_start().is_none());
    let id = _state_request(&mut process);
    let mut saved = process._selected.clone().unwrap();
    saved.session.session_id = "saved-native".into();
    saved.session.directory = std::env::temp_dir();
    assert!(
        process
            .handle(Message::StateResponse {
                request_id: id,
                response: nanika_protocol::ExtensionStateResponse::Read {
                    schema_version: 1,
                    revision: 4,
                    value: serde_json::json!({"selectedSession": saved})
                }
            })
            .is_none()
    );
    let (_, directory, locator) = process.take_session_start().unwrap();
    assert_eq!(directory, saved.session.directory);
    assert_eq!(locator, Some(saved.session));
    assert!(process.take_session_start().is_none());
}

#[test]
fn native_restore_does_not_require_a_new_conversation_directory_preference() {
    let mut process = _codex_open_with_directory(None);
    assert!(process.take_session_start().is_none());
    let id = _state_request(&mut process);
    let mut saved = process._selected.clone().unwrap();
    saved.session.session_id = "saved-native".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    let (_, directory, locator) = process.take_session_start().unwrap();
    assert_eq!(directory, saved.session.directory);
    assert_eq!(locator, Some(saved.session));
}

#[test]
fn native_creation_requires_a_directory_after_confirming_no_saved_selection() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(process.take_session_start().is_none());
    assert!(process.take_state_request().is_none());
    assert!(_send_enabled(&process));
    assert!(!process._worker_running);
    let nanika_protocol::View::Conversation { conversation } =
        process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    conversation.validate().unwrap();
    let setup = conversation.setup.unwrap();
    assert_eq!(setup.primary_action_id, "use-default-directory");

    assert!(conversation.metadata.is_empty());
    assert!(
        !conversation
            .actions
            .iter()
            .any(|action| action.id == "recover")
    );
    assert!(
        process
            ._conversation
            .as_ref()
            .unwrap()
            .context
            .directory
            .is_none()
    );
}

#[test]
fn default_directory_starts_only_after_explicit_choice_and_rejects_duplicate_submission() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(process.take_session_start().is_none());
    let conversation = process._conversation.as_ref().unwrap();
    let nanika_protocol::View::Conversation { conversation: view } = conversation.publication()
    else {
        panic!()
    };
    let binding = view.binding.clone();
    let revision = conversation.revision;
    let event = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding: binding.clone(),
            submission_id: 1.try_into().unwrap(),
            action_id: "use-default-directory".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    assert!(matches!(
        process._conversation_event("default".into(), 1, revision, "conversation", event.clone()),
        Some(Message::ViewUpdated { .. })
    ));
    let (_, directory, locator) = process.take_session_start().unwrap();
    assert!(directory.is_absolute() && directory.is_dir());
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    assert!(locator.is_none());
    assert_eq!(
        process._selected.as_ref().unwrap().session.directory,
        directory
    );
    let conversation = process._conversation.as_ref().unwrap();
    let nanika_protocol::View::Conversation {
        conversation: after
    } = conversation.publication()
    else {
        panic!()
    };
    after.validate().unwrap();
    assert_eq!(after.binding, binding);
    assert!(after.setup.is_none());
    let revision = conversation.revision;
    assert!(matches!(
        process._conversation_event("duplicate".into(), 1, revision, "conversation", event),
        Some(Message::Error { .. })
    ));
    assert!(process.take_session_start().is_none());
    process.session_closed(Some("Connection reset before a native ID was returned"));
    let conversation = process._conversation.as_ref().unwrap();
    let revision = conversation.revision;
    let retry = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding,
            submission_id: 2.try_into().unwrap(),
            action_id: "recover".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    assert!(matches!(
        process._conversation_event("retry-default".into(), 1, revision, "conversation", retry),
        Some(Message::ViewUpdated { .. })
    ));
    let (_, retried_directory, locator) = process.take_session_start().unwrap();
    assert_eq!(retried_directory, directory);
    assert!(locator.is_none());
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn chosen_project_directory_connects_after_configuration_apply_without_rebinding_input() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    let mut values = configuration::configuration().into_values();
    let directory = std::env::temp_dir();
    values.insert("chat.directory".into(), serde_json::json!([directory]));
    assert!(matches!(
        process.handle(Message::ConfigurationChanged {
            request_id: "choose".into(),
            configuration: nanika_protocol::ExtensionConfiguration::new(values)
        }),
        Some(Message::ConfigurationApplied { .. })
    ));
    let (_, requested, locator) = process.take_session_start().unwrap();
    assert_eq!(requested, directory);
    assert!(locator.is_none());
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(after.binding, before.binding);
    assert!(after.setup.is_none());
    after.validate().unwrap();
    assert!(!after.metadata.is_empty());
}

#[test]
fn directory_setup_does_not_start_the_previous_provider_after_disabling_it() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let mut values = configuration::configuration().into_values();
    values.insert(
        "chat.directory".into(),
        serde_json::json!([std::env::temp_dir()])
    );
    values.insert("chat.codex.enabled".into(), false.into());
    process.handle(Message::ConfigurationChanged {
        request_id: "disabled".into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(values)
    });
    assert!(process.take_session_start().is_none());
    let nanika_protocol::View::Conversation { conversation } =
        process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    conversation.validate().unwrap();
    assert!(conversation.setup.is_none());
    assert!(
        !conversation
            .actions
            .iter()
            .any(|action| action.id == "use-default-directory")
    );
}

#[test]
fn native_selection_persists_the_confirmed_directory_with_its_session_id() {
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let (_, requested, _) = process.take_session_start().unwrap();
    let confirmed = std::env::temp_dir();
    assert_ne!(requested, confirmed);
    process.session_event(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "native-confirmed"
        )),
        confirmed.clone(),
        Vec::new()
    ));
    if let Some(selected) = process._selected.as_ref() {
        let locator = selected.session.clone();
        process.session_event(nanika_extension_chat::session::SessionEvent::Resumable { locator });
    }

    let Some(Message::StateRequest {
        request_id,
        request: nanika_protocol::ExtensionStateRequest::Replace { value, .. }
    }) = process.take_state_request()
    else {
        panic!("selection was not persisted")
    };
    assert_eq!(
        value["selectedSession"]["session"]["sessionId"],
        "native-confirmed"
    );
    assert_eq!(
        value["selectedSession"]["session"]["directory"],
        serde_json::json!(confirmed)
    );
    assert!(_send_enabled(&process));
    process.handle(Message::StateResponse {
        request_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(_send_enabled(&process));
    assert_eq!(
        process._conversation.as_ref().unwrap().context.directory,
        Some(confirmed)
    );
}

#[test]
fn native_identity_is_visible_before_persistence_and_saved_only_after_turn_admission() {
    use nanika_extension_chat::session::{SessionEvent, SessionLocator};
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    process.take_session_start().unwrap();
    process.session_event(SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "cli-owned"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    assert!(process.take_state_request().is_none());
    assert!(process._state.saved.is_none());
    process.session_event(SessionEvent::Message {
        session: "cli-owned".into(),
        message: nanika_extension_chat::ProviderMessage::new(
            "reply".into(),
            nanika_protocol::ConversationMessageRole::Assistant,
            "First streamed token".into()
        ),
        append: true
    });
    let nanika_protocol::View::Conversation { conversation } =
        process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(conversation.transcript.count, 1);
    process.session_event(SessionEvent::Resumable {
        locator: SessionLocator {
            session_id: "cli-owned".into(),
            directory: std::env::temp_dir()
        }
    });
    let id = _state_request(&mut process);
    assert!(_send_enabled(&process));
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert_eq!(
        process._state.saved.as_ref().unwrap().session.session_id,
        "cli-owned"
    );
}

#[test]
fn denied_state_read_never_starts_native_creation_and_foreign_installation_is_not_restored() {
    use nanika_protocol::ExtensionStateResponse as Response;
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: Response::Failed {
            kind: nanika_protocol::ExtensionStateFailureKind::PermissionDenied
        }
    });
    assert!(process.take_session_start().is_none());
    assert!(_send_enabled(&process));

    let mut process = _codex_open();
    let id = _state_request(&mut process);
    let mut saved = process._selected.clone().unwrap();
    saved.session.session_id = "foreign-native".into();
    saved.data_root = saved.data_root.join("different-account-root");
    process.handle(Message::StateResponse {
        request_id: id,
        response: Response::Read {
            schema_version: 1,
            revision: 1,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert!(process.take_session_start().unwrap().2.is_none());
}

#[test]
fn modes_navigate_only_on_user_actions_and_commit_after_native_acknowledgement() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_extension_chat::{ProviderMode, ProviderModes, ProviderSessionSnapshot};
    use nanika_protocol::{ActionInvocation, ConversationEvent, NavigationEffect, ViewEvent};
    let mut process = ChatProcess::default();
    process.handle(Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: configuration::configuration()
    });
    process._conversation = Some(Default::default());
    process._worker_running = true;
    process.session_event(SessionEvent::Created(
        Box::new(
            ProviderSessionSnapshot::new("native").modes(ProviderModes::new(
                "workspace-write",
                vec![
                    ProviderMode::new("workspace-write", "Workspace access"),
                    ProviderMode::new("read-only", "Read-only"),
                ]
            ))
        ),
        std::env::temp_dir(),
        Vec::new()
    ));
    if let Some(selected) = process._selected.as_ref() {
        let locator = selected.session.clone();
        process.session_event(nanika_extension_chat::session::SessionEvent::Resumable { locator });
    }

    let revision = process._conversation.as_ref().unwrap().revision;
    let response = process
        .handle(Message::ViewEvent {
            request_id: "modes".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding: "codex-conversation".into(),
                    submission_id: 1.try_into().unwrap(),
                    control_id: "composer".into(),
                    text: "/permissions".into()
                }
            }
        })
        .unwrap();
    let Message::ViewUpdated {
        effect: NavigationEffect::Push { view_id, view, .. },
        view: Some(nanika_protocol::View::Conversation { .. }),
        ..
    } = response
    else {
        panic!()
    };
    assert_eq!(view_id, "modes");
    let nanika_protocol::View::List { list } = *view else {
        panic!()
    };
    let item = list.sections[0].items[1].id.clone();
    let revision = process._conversation.as_ref().unwrap().revision;
    assert!(matches!(
        process.handle(Message::ViewEvent {
            request_id: "select".into(),
            generation: 1,
            view_id: "modes".into(),
            revision,
            event: ViewEvent::ActionInvoked {
                item_id: Some(item),
                action_id: "select-mode".into(),
                invocation: ActionInvocation::Explicit
            }
        }),
        Some(Message::ViewUpdated {
            effect: NavigationEffect::Pop,
            view: None,
            ..
        })
    ));
    assert!(
        matches!(process.take_session_command(), Some(nanika_extension_chat::session::SessionCommand::SetMode { mode }) if mode == "read-only")
    );
    assert!(_send_enabled(&process));
    process.session_event(SessionEvent::Configured {
        session: "native".into(),
        config: None,
        metadata: Vec::new(),
        pending: true,
        modes: ProviderModes::new(
            "read-only",
            vec![
                ProviderMode::new("read-only", "Read-only"),
                ProviderMode::new("workspace-write", "Workspace"),
            ]
        )
    });
    assert!(_send_enabled(&process));
    let revision = process._conversation.as_ref().unwrap().revision;
    assert!(matches!(
        process.handle(Message::ViewEvent {
            request_id: "refresh".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Invalidated
        }),
        Some(Message::ViewUpdated {
            effect: NavigationEffect::None,
            view: Some(_),
            ..
        })
    ));
}

fn _ready_codex() -> ChatProcess {
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(process.take_session_start().is_some());
    process.session_event(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "confirmed-native"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    if let Some(selected) = process._selected.as_ref() {
        let locator = selected.session.clone();
        process.session_event(nanika_extension_chat::session::SessionEvent::Resumable { locator });
    }

    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(_send_enabled(&process));
    process
        ._conversation
        .as_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Previously completed user message".into()
        })
        .unwrap();
    assert!(process.take_session_command().is_some());
    process.session_event(nanika_extension_chat::session::SessionEvent::Finished {
        submission: 1,
        result: Ok(nanika_extension_chat::ProviderTurnOutcome::Completed)
    });
    assert!(_send_enabled(&process));
    process
}

fn _recover(process: &mut ChatProcess, submission: u32) -> Message {
    let conversation = process._conversation.as_ref().unwrap();
    let nanika_protocol::View::Conversation { conversation: view } = conversation.publication()
    else {
        panic!()
    };
    process
        .handle(Message::ViewEvent {
            request_id: "recover".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conversation.revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: view.binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "recover".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        })
        .unwrap()
}

#[test]
fn explicit_provider_choice_is_saved_before_setup_and_next_invocation_skips_inventory() {
    let mut process = _codex_open_with_directory(None);
    assert!(matches!(
        process._open_provider(
            nanika_extension_chat::Provider::Codex,
            "explicit".into(),
            1,
            1
        ),
        Message::ViewUpdated { .. }
    ));
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let Message::StateRequest {
        request_id,
        request: nanika_protocol::ExtensionStateRequest::Replace { value, .. }
    } = process.take_state_request().unwrap()
    else {
        panic!()
    };
    assert_eq!(value, serde_json::json!({"preferredProvider": "codex"}));
    assert!(process.take_session_start().is_none());
    process.handle(Message::StateResponse {
        request_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(process._state.saved.is_none());
    assert_eq!(
        process._state.preferred,
        Some(nanika_extension_chat::Provider::Codex)
    );
    process.handle(Message::ViewClose {
        request_id: "close".into(),
        view_id: "conversation".into()
    });
    let Some(Message::Result {
        effect: nanika_protocol::NavigationEffect::Push { view_id, view, .. },
        ..
    }) = process.handle(_invoke())
    else {
        panic!()
    };
    assert_eq!(view_id, "conversation");
    view.validate().unwrap();
    assert!(process.take_discovery_request().is_none());
    assert!(process.take_session_start().is_none());
}

#[test]
fn remembered_provider_opens_before_discovery_and_probes_only_codex() {
    for found in [true, false] {
        let mut process = ChatProcess::default();
        process.handle(Message::Initialize {
            request_id: "init".into(),
            protocol: PROTOCOL_NAME.into(),
            configuration: configuration::configuration()
        });
        assert!(process.handle(_invoke()).is_none());
        let id = _state_request(&mut process);
        process.handle(Message::StateResponse {
            request_id: id,
            response: nanika_protocol::ExtensionStateResponse::Read {
                schema_version: 1,
                revision: 1,
                value: serde_json::json!({"preferredProvider": "codex"})
            }
        });
        let Some(Message::Result {
            effect: nanika_protocol::NavigationEffect::Push { view_id, view, .. },
            ..
        }) = process.take_invocation_result()
        else {
            panic!()
        };
        assert_eq!(view_id, "conversation");
        let nanika_protocol::View::Conversation { conversation } = *view else {
            panic!()
        };
        conversation.validate().unwrap();
        assert!(conversation.loading.is_some());
        let binding = conversation.binding;
        assert!(process._providers.installations.is_empty());
        let requested = process.take_discovery_request().unwrap();
        assert_eq!(requested.providers.len(), 1);
        assert_eq!(
            requested.providers[0].provider,
            nanika_extension_chat::Provider::Codex
        );
        assert!(!process._has_background_work());
        process
            ._conversation
            .as_mut()
            .unwrap()
            .event(nanika_protocol::ConversationEvent::TextSubmitted {
                binding: binding.clone(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "First input during discovery".into()
            })
            .unwrap();
        assert!(process.take_session_command().is_none());
        process.started(7);
        assert!(process.take_invocation_result().is_none());
        process.complete(
            7,
            Ok(if found {
                _codex_open()._providers.installations
            } else {
                Vec::new()
            })
        );
        assert!(process.take_invocation_result().is_none());
        let nanika_protocol::View::Conversation { conversation } =
            process._conversation.as_ref().unwrap().publication()
        else {
            panic!()
        };
        assert_eq!(conversation.binding, binding);
        if found {
            assert!(process._retained.is_empty());
            assert_eq!(process._conversation.as_ref().unwrap().commands.len(), 1);
            assert!(process.take_session_command().is_none());
            assert!(process.take_state_request().is_none());
            assert!(conversation.loading.is_some());
            assert!(!process._restarting);
            assert!(!process.take_session_close());
        } else {
            assert!(conversation.loading.is_none());
            assert!(!process._has_background_work());
            assert!(process._conversation.as_ref().unwrap().commands.is_empty());
            process
                ._conversation
                .as_mut()
                .unwrap()
                .event(nanika_protocol::ConversationEvent::TextSubmitted {
                    binding: binding.clone(),
                    control_id: "composer".into(),
                    submission_id: 2.try_into().unwrap(),
                    text: "Retry discovery on this input".into()
                })
                .unwrap();
            assert!(process.take_session_command().is_none());
            assert!(process.take_discovery_request().is_some());
            assert_eq!(process._conversation.as_ref().unwrap().commands.len(), 1);
            assert!(
                conversation
                    .actions
                    .iter()
                    .any(|action| action.id == "providers" && action.enabled)
            );
        }
    }
}

#[test]
fn entry_state_failure_completes_invocation_explicitly_and_can_be_retried() {
    let mut process = ChatProcess::default();
    process.handle(Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: configuration::configuration()
    });
    assert!(process.handle(_invoke()).is_none());
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Failed {
            kind: nanika_protocol::ExtensionStateFailureKind::Storage
        }
    });
    assert!(
        matches!(process.take_invocation_result(), Some(Message::Error { error, .. }) if error.code == "state_unavailable")
    );
    assert!(process.take_invocation_result().is_none());
    assert!(process.handle(_invoke()).is_none());
    assert!(process.take_state_request().is_some());
}

#[test]
fn switching_inventory_pushes_then_pops_without_rebinding_and_stays_available_during_work() {
    let mut process = _ready_codex();
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    let event = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding: before.binding.clone(),
            submission_id: 2.try_into().unwrap(),
            action_id: "providers".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    let response = process._conversation_event(
        "switch".into(),
        1,
        process._conversation.as_ref().unwrap().revision,
        "conversation",
        event
    );
    assert!(
        matches!(response, Some(Message::ViewUpdated { effect: nanika_protocol::NavigationEffect::Push { view_id, .. }, .. }) if view_id == "provider-switch")
    );
    let response = process._open_provider(
        nanika_extension_chat::Provider::Codex,
        "return".into(),
        1,
        1
    );
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Pop,
            ..
        }
    ));
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(before.binding, after.binding);
    assert_eq!(before.transcript, after.transcript);
    process
        ._conversation
        .as_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::TextSubmitted {
            binding: after.binding.clone(),
            control_id: "composer".into(),
            submission_id: 3.try_into().unwrap(),
            text: "accepted work".into()
        })
        .unwrap();
    // The event loop dispatches accepted input before reading the next UI event.
    assert!(matches!(
        process.take_session_command(),
        Some(nanika_extension_chat::session::SessionCommand::Prompt { .. })
    ));
    let nanika_protocol::View::Conversation {
        conversation: working
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert!(
        working
            .actions
            .iter()
            .find(|action| action.id == "providers")
            .unwrap()
            .enabled
    );
    assert!(
        process
            ._conversation
            .as_mut()
            .unwrap()
            .event(nanika_protocol::ConversationEvent::ActionInvoked {
                binding: after.binding,
                submission_id: 4.try_into().unwrap(),
                action_id: "providers".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .is_ok()
    );
}

fn _invoke() -> Message {
    Message::Invoke {
        request_id: "entry".into(),
        generation: 1,
        entry_id: "chat".into(),
        action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
    }
}

fn _codex_open() -> ChatProcess {
    _codex_open_in(std::env::current_dir().unwrap())
}

fn _codex_open_in(directory: std::path::PathBuf) -> ChatProcess {
    _codex_open_with_directory(Some(directory))
}

fn _codex_open_with_directory(directory: Option<std::path::PathBuf>) -> ChatProcess {
    let mut process = ChatProcess::default();
    let mut values = configuration::configuration().into_values();
    values.insert(
        "chat.directory".into(),
        serde_json::json!(directory.into_iter().collect::<Vec<_>>())
    );
    process.handle(Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(values)
    });
    process
        ._providers
        .installations
        .push(nanika_extension_chat::ProviderInstallation {
            provider: nanika_extension_chat::Provider::Codex,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "test".into()
            },
            executable: Some(nanika_platform::ResolvedExecutable {
                candidate: nanika_platform::ExecutableCandidate::inspect(
                    &std::env::current_exe().unwrap()
                )
                .unwrap(),
                search_path: Default::default()
            })
        });
    // Connection tests exercise native locator recovery independently of explicit provider choice.
    process._connect_provider(process.provider()).unwrap();
    process._conversation.as_mut().unwrap().reopen();
    process
}

fn _state_request(process: &mut ChatProcess) -> String {
    match process.take_state_request().unwrap() {
        Message::StateRequest { request_id, .. } => request_id,
        _ => panic!()
    }
}

fn _send_enabled(process: &ChatProcess) -> bool {
    let view = process._conversation.as_ref().unwrap().publication();
    view.validate().unwrap();
    let nanika_protocol::View::Conversation { conversation } = view else {
        panic!()
    };
    conversation
        .actions
        .iter()
        .find(|action| action.id == "send")
        .unwrap()
        .enabled
}

#[test]
fn first_inputs_wait_for_startup_and_failed_start_is_retried_only_by_new_input() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ConversationEvent, ExtensionStateResponse, View};
    let mut process = _codex_open_with_directory(Some(std::env::temp_dir()));
    for submission in 1..=2 {
        let conversation = process._conversation.as_mut().unwrap();
        let View::Conversation { conversation: view } = conversation.publication() else {
            panic!()
        };
        conversation
            .event(ConversationEvent::TextSubmitted {
                binding: view.binding,
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: format!("input {submission}")
            })
            .unwrap();
        assert!(process.take_session_command().is_none());
    }
    assert_eq!(process._conversation.as_ref().unwrap().commands.len(), 2);
    assert!(process.take_session_start().is_none());
    let request_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id,
        response: ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    // State resolution alone does not create a worker or allow premature dispatch.
    assert!(process.take_session_command().is_none());
    assert!(process.take_session_start().is_some());
    assert!(
        matches!(process.take_session_command(), Some(SessionCommand::Prompt { submission: 1, text }) if text.text() == "input 1")
    );
    process.session_disconnected("native process spawn failed");
    assert!(process.take_session_command().is_none());
    assert!(process.take_session_start().is_none());
    let conversation = process._conversation.as_mut().unwrap();
    let View::Conversation { conversation: view } = conversation.publication() else {
        panic!()
    };
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: view.binding,
            control_id: "composer".into(),
            submission_id: 3.try_into().unwrap(),
            text: "explicit retry".into()
        })
        .unwrap();
    assert!(process.take_session_command().is_none());
    assert!(process.take_session_start().is_some());
    assert!(
        matches!(process.take_session_command(), Some(SessionCommand::Prompt { submission: 3, text }) if text.text() == "explicit retry")
    );
    assert!(process.take_session_command().is_none());
}

#[test]
fn retained_failure_keeps_route_revision_and_navigation_usable() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ActionInvocation, ConversationEvent, View, ViewEvent};
    let mut process = _ready_codex();
    let session = process
        ._conversation
        .as_ref()
        .unwrap()
        .native_session()
        .unwrap()
        .to_owned();
    process.session_disconnected(
        "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer"
    );
    process._park_current();
    let mut newer = crate::chat_conversation::ChatConversation::default();
    newer.revision = 1000;
    newer.commands.push_back(SessionCommand::Load {
        session,
        directory: std::env::temp_dir()
    });
    process._conversation = Some(newer);
    assert!(process.take_session_command().is_none());
    let previous = process._conversation.as_ref().unwrap().revision;
    assert!(
        previous > 1000,
        "Retained sessions must advance the mounted route revision"
    );
    assert!(matches!(process.handle(Message::ViewEvent {
        request_id: "refresh".into(), generation: 1, view_id: "conversation".into(),
        revision: 1000, event: ViewEvent::Invalidated
    }), Some(Message::ViewUpdated { revision, .. }) if revision > previous));
    // A failed worker does not retire the UI. Exercise real protocol dispatch,
    // including child navigation and reopening the conversation after Esc.
    for action in ["history", "new", "providers"] {
        let state = process._conversation.as_mut().unwrap();
        state.close_child("history");
        state.open = false;
        state.reopen();
        let revision = state.revision;
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        assert!(
            matches!(
                process.handle(Message::ViewEvent {
                    request_id: action.into(),
                    generation: 1,
                    view_id: "conversation".into(),
                    revision,
                    event: ViewEvent::Conversation {
                        event: ConversationEvent::ActionInvoked {
                            binding: conversation.binding,
                            submission_id: 1.try_into().unwrap(),
                            action_id: action.into(),
                            invocation: ActionInvocation::Explicit
                        }
                    }
                }),
                Some(Message::ViewUpdated { .. })
            ),
            "Action {action} failed after a provider error"
        );
    }
}

#[test]
fn new_after_failure_acknowledges_the_replacement_conversation() {
    use nanika_protocol::{ActionInvocation, ConversationEvent, View, ViewEvent};
    let mut process = _ready_codex();
    process.session_disconnected("native startup failed");
    let state = process._conversation.as_ref().unwrap();
    let revision = state.revision;
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let old_binding = conversation.binding.clone();
    let mut response = process
        .handle(Message::ViewEvent {
            request_id: "new".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: conversation.binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "new".into(),
                    invocation: ActionInvocation::Explicit
                }
            }
        })
        .unwrap();
    assert!(process.take_session_command().is_none());
    process.refresh_conversation_reply(&mut response);
    let Message::ViewUpdated {
        view: Some(View::Conversation { conversation }),
        revision: next,
        ..
    } = response
    else {
        panic!()
    };
    assert!(next > revision);
    assert_ne!(conversation.binding, old_binding);
    assert!(conversation.transcript.count == 0);
    assert!(matches!(
        process.handle(Message::ViewEvent {
            request_id: "history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: next,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: conversation.binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: ActionInvocation::Explicit
                }
            }
        }),
        Some(Message::ViewUpdated { .. })
    ));
}

#[test]
fn new_during_startup_preserves_accepted_input_in_its_original_owner() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ActionInvocation, ConversationEvent, ExtensionStateResponse, View};
    let mut process = _codex_open_in(std::env::temp_dir());
    let original_owner = process.active_owner();
    let request_id = _state_request(&mut process);
    let conversation = process._conversation.as_mut().unwrap();
    let View::Conversation { conversation: view } = conversation.publication() else {
        panic!()
    };
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: view.binding.clone(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "accepted before startup".into()
        })
        .unwrap();
    assert!(process.take_session_command().is_none());
    process
        ._conversation
        .as_mut()
        .unwrap()
        .event(ConversationEvent::ActionInvoked {
            binding: view.binding,
            submission_id: 2.try_into().unwrap(),
            action_id: "new".into(),
            invocation: ActionInvocation::Explicit
        })
        .unwrap();
    assert!(process.take_session_command().is_none());
    assert_ne!(process.active_owner(), original_owner);
    assert!(
        process
            ._retained
            .get(&original_owner)
            .unwrap()
            .conversation
            .has_background_work()
    );
    assert!(process.take_background_start().is_none());
    process.handle(Message::StateResponse {
        request_id,
        response: ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let (owner, _, _, _, _) = process.take_background_start().unwrap();
    assert_eq!(owner, original_owner);
    let (owner, command) = process.take_background_command().unwrap();
    assert_eq!(owner, original_owner);
    assert!(
        matches!(command, SessionCommand::Prompt { text, .. } if text.text() == "accepted before startup")
    );
    assert!(process.take_background_command().is_none());
    let View::Conversation {
        conversation: visible
    } = process._conversation.as_ref().unwrap().publication()
    else {
        panic!()
    };
    assert!(visible.transcript.count == 0);
}

#[test]
fn reopening_a_retiring_connection_waits_for_its_terminal_event() {
    use nanika_extension_chat::session::SessionCommand;
    let mut process = _ready_codex();
    let owner = process.active_owner();
    let locator = process._selected.as_ref().unwrap().session.clone();
    process._park_current();
    assert!(process._retained[&owner].retiring);
    assert!(!process._retained[&owner].closed);
    let mut replacement = crate::chat_conversation::ChatConversation::default();
    replacement.revision = 1000;
    replacement.commands.push_back(SessionCommand::Load {
        session: locator.session_id.clone(),
        directory: locator.directory.clone()
    });
    process._conversation = Some(replacement);
    process._active_owner = 1;
    assert!(process.take_session_command().is_none());
    assert_eq!(process.active_owner(), owner);
    assert!(process.take_session_start().is_none());
    process.owned_closed(owner, None);
    assert_eq!(process.take_session_start().unwrap().2, Some(locator));
    assert!(!process._restarting);
}

#[test]
fn cached_state_without_directory_opens_setup_instead_of_launching_an_empty_path() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    process._connect_provider(process.provider()).unwrap();
    assert!(process.take_session_start().is_none());
    assert!(!process._worker_running);
    assert!(process._conversation.as_ref().unwrap().needs_directory());
    assert!(_send_enabled(&process));
}

#[test]
fn opening_history_updates_the_locator_used_by_later_automatic_reconnects() {
    use nanika_extension_chat::session::SessionCommand;
    let mut process = _ready_codex();
    let directory = std::env::temp_dir();
    process
        ._conversation
        .as_mut()
        .unwrap()
        .commands
        .push_back(SessionCommand::Load {
            session: "another-native-thread".into(),
            directory: directory.clone()
        });
    assert!(process.take_session_command().is_none());
    let locator = process._selected.as_ref().unwrap().session.clone();
    assert_eq!(locator.session_id, "another-native-thread");
    assert_eq!(locator.directory, directory);
    assert_eq!(process.take_session_start().unwrap().2, Some(locator));
}

#[test]
fn history_connection_does_not_wait_for_visible_conversation_metadata() {
    let mut process = _ready_codex();
    process._conversation.as_mut().unwrap().context.directory = None;
    let (_, directory) = process.history_connection().unwrap();
    assert_eq!(directory, std::env::temp_dir());
}

#[test]
fn published_codex_slash_commands_satisfy_host_view_response_contract() {
    use nanika_protocol::{ConversationEvent, NavigationEffect, ViewEvent};
    let mut process = _ready_codex();
    let mut submission = process
        ._conversation
        .as_ref()
        .unwrap()
        .last_operation_submission()
        .map_or(0, |id| id.get());
    let mut send_slash = |process: &mut ChatProcess, text: &str| {
        submission += 1;
        let conversation = process._conversation.as_ref().unwrap();
        let revision = conversation.revision;
        let event = ViewEvent::Conversation {
            event: ConversationEvent::TextSubmitted {
                binding: conversation.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: text.into()
            }
        };
        let mut response = process
            .handle(Message::ViewEvent {
                request_id: format!("slash-{submission}"),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: event.clone()
            })
            .unwrap();
        let _ = process.take_session_command();
        process.refresh_conversation_reply(&mut response);
        let Message::ViewUpdated {
            revision: response_revision,
            effect,
            view,
            ..
        } = response
        else {
            panic!("expected ViewUpdated for {text}: {response:?}");
        };
        assert!(response_revision > revision, "{text} must advance revision");
        if let Some(view) = &view {
            view.validate().unwrap();
        }
        event.validate_response(view.as_ref()).unwrap();
        effect
    };

    let effect = send_slash(&mut process, "/permissions");
    assert!(matches!(effect, NavigationEffect::Push { ref view_id, .. } if view_id == "modes"));
    process.handle(Message::ViewClose {
        request_id: "close-modes".into(),
        view_id: "modes".into()
    });

    let effect = send_slash(&mut process, "/resume");
    assert!(matches!(effect, NavigationEffect::Push { ref view_id, .. } if view_id == "history"));
    process.handle(Message::ViewClose {
        request_id: "close-history".into(),
        view_id: "history".into()
    });

    let effect = send_slash(&mut process, "/rename New Title");
    assert!(matches!(effect, NavigationEffect::None));

    let effect = send_slash(&mut process, "/new");
    assert!(matches!(effect, NavigationEffect::None));
}

#[test]
fn configuration_change_requests_history_worker_restart() {
    let mut process = _ready_codex();
    let _ = process.take_history_close();
    assert!(!process.take_history_close());
    let response = process.handle(Message::ConfigurationChanged {
        request_id: "cfg-1".into(),
        configuration: configuration::configuration()
    });
    assert!(matches!(
        response,
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(process.take_history_close());
    assert!(!process.take_history_close());
}

#[test]
fn unsupported_slash_commands_surface_explicit_provider_error_and_retry_actions_are_reachable() {
    use nanika_protocol::{ConversationEvent, ConversationOperationState, View, ViewEvent};
    let mut process = _ready_codex();
    let conversation = process._conversation.as_ref().unwrap();
    let revision = conversation.revision;
    let submission = conversation
        .last_operation_submission()
        .map_or(0, |id| id.get())
        + 1;
    let event = ViewEvent::Conversation {
        event: ConversationEvent::TextSubmitted {
            binding: conversation.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: submission.try_into().unwrap(),
            text: "/compact".into()
        }
    };
    let response = process
        .handle(Message::ViewEvent {
            request_id: "unsupported-slash".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: event.clone()
        })
        .unwrap();
    let Message::ViewUpdated {
        revision: response_revision,
        view: Some(view),
        ..
    } = response
    else {
        panic!("unsupported slash command must not be swallowed into invalid_view_event");
    };
    assert!(response_revision > revision);
    event.validate_response(Some(&view)).unwrap();
    let View::Conversation { conversation: view } = view else {
        panic!();
    };
    assert!(matches!(
        view.operation.as_ref().map(|operation| &operation.state),
        Some(ConversationOperationState::Failed { .. })
    ));

    // State failure always publishes retry-state regardless of error wording.
    process
        ._conversation
        .as_mut()
        .unwrap()
        .state_failed("Session selection changed concurrently.");
    let View::Conversation { conversation: view } = process
        ._conversation
        .as_ref()
        .unwrap()
        .publication_for("conversation")
    else {
        panic!();
    };
    assert!(view.actions.iter().any(|action| action.id == "retry-state"));

    // Configuration change in conversation view exposes recover and rescans when installations were cleared.
    let mut process = _ready_codex();
    let _ = process.handle(Message::ConfigurationChanged {
        request_id: "cfg-2".into(),
        configuration: configuration::configuration()
    });
    process._conversation.as_mut().unwrap().connection_changed = true;
    let View::Conversation { conversation: view } = process
        ._conversation
        .as_ref()
        .unwrap()
        .publication_for("conversation")
    else {
        panic!();
    };
    assert!(view.actions.iter().any(|action| action.id == "recover"));
    let revision = process._conversation.as_ref().unwrap().revision;
    let next_sub = process
        ._conversation
        .as_ref()
        .unwrap()
        .last_operation_submission()
        .map_or(0, |id| id.get())
        + 1;
    let _ = process.handle(Message::ViewEvent {
        request_id: "recover-config".into(),
        generation: 1,
        view_id: "conversation".into(),
        revision,
        event: ViewEvent::Conversation {
            event: ConversationEvent::ActionInvoked {
                binding: view.binding,
                submission_id: next_sub.try_into().unwrap(),
                action_id: "recover".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    });
    assert!(process.take_discovery_request().is_some());
}

#[test]
fn history_search_same_text_advances_revision_and_read_only_commands_drain_without_worker() {
    use nanika_protocol::ViewEvent;
    let mut process = _ready_codex();
    let conversation = process._conversation.as_mut().unwrap();
    conversation.show_history();
    let revision = conversation.revision;
    let response = process
        .handle(Message::ViewEvent {
            request_id: "same-query".into(),
            generation: 1,
            view_id: "history".into(),
            revision,
            event: ViewEvent::SearchChanged {
                text: String::new(),
                minimum_items: 1.try_into().unwrap()
            }
        })
        .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            revision: response_revision,
            view: Some(_),
            ..
        } if response_revision > revision
    ));
    let _ = process.handle(Message::ViewEvent {
        request_id: "new-query".into(),
        generation: 1,
        view_id: "history".into(),
        revision: process._conversation.as_ref().unwrap().revision,
        event: ViewEvent::SearchChanged {
            text: "alpha".into(),
            minimum_items: 1.try_into().unwrap()
        }
    });
    process._worker_running = false;
    assert!(process.take_read_only_command().is_some());
}

#[test]
fn history_selection_and_default_directory_promote_conversation_over_onboarding_routes() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_protocol::{ConversationEvent, NavigationEffect, View, ViewEvent};
    for onboarding in [false, true] {
        let mut process = _ready_codex();
        if onboarding {
            process._providers_root_open = true;
            process._providers.open = true;
            process._conversation.as_mut().unwrap().choose_directory();
        }
        let conversation = process._conversation.as_ref().unwrap();
        let submission = conversation.last_operation_submission().unwrap().get() + 1;
        let response = process
            .handle(Message::ViewEvent {
                request_id: "open-history".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision: conversation.revision,
                event: ViewEvent::Conversation {
                    event: ConversationEvent::ActionInvoked {
                        binding: conversation.binding().into(),
                        submission_id: submission.try_into().unwrap(),
                        action_id: "history".into(),
                        invocation: nanika_protocol::ActionInvocation::Explicit
                    }
                }
            })
            .unwrap();
        assert!(
            matches!(response, Message::ViewUpdated { effect: NavigationEffect::Push { ref view_id, .. }, .. } if view_id == "history")
        );
        process.take_session_command();
        process.session_event(SessionEvent::History(Ok(Box::new(serde_json::from_value(serde_json::json!({
            "sessions": [{"sessionId": "from-history", "cwd": std::env::temp_dir(), "title": "Chosen history"}]
        })).unwrap()))));
        let conversation = process._conversation.as_ref().unwrap();
        let View::List { list } = conversation.publication_for("history") else {
            panic!()
        };
        let mut response = process
            .handle(Message::ViewEvent {
                request_id: "choose-history".into(),
                generation: 1,
                view_id: "history".into(),
                revision: conversation.revision,
                event: ViewEvent::ActionInvoked {
                    item_id: Some(list.sections[0].items[0].id.clone()),
                    action_id: "load".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            })
            .unwrap();
        assert!(
            matches!(response, Message::ViewUpdated { effect: NavigationEffect::Promote { ref view_id }, .. } if view_id == "conversation")
        );
        process.take_session_command();
        process.refresh_conversation_reply(&mut response);
        let conversation = process._conversation.as_ref().unwrap();
        let View::Conversation { conversation: view } =
            conversation.publication_for("conversation")
        else {
            panic!()
        };
        assert!(view.setup.is_none());
        assert!(conversation.child_view().is_none());
        if onboarding {
            process.handle(Message::ViewClose {
                request_id: "close-providers".into(),
                view_id: "providers".into()
            });
            assert!(!process._providers_root_open);
        }
        process.handle(Message::ViewClose {
            request_id: "leave-conversation".into(),
            view_id: "conversation".into()
        });
        assert!(!process._conversation.as_ref().unwrap().open);
    }

    let mut process = _ready_codex();
    process._providers_root_open = true;
    process._providers.open = true;
    process._conversation.as_mut().unwrap().choose_directory();
    let conversation = process._conversation.as_ref().unwrap();
    let submission = conversation.last_operation_submission().unwrap().get() + 1;
    let response = process
        .handle(Message::ViewEvent {
            request_id: "use-default-directory".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conversation.revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: conversation.binding().into(),
                    submission_id: submission.try_into().unwrap(),
                    action_id: "use-default-directory".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        })
        .unwrap();
    assert!(
        matches!(response, Message::ViewUpdated { effect: NavigationEffect::Promote { ref view_id }, .. } if view_id == "conversation")
    );
}

fn _transcript_messages(process: &ChatProcess) -> Vec<nanika_protocol::ConversationMessage> {
    let conversation = process._conversation.as_ref().unwrap();
    let source = conversation.transcript_source();
    let request = nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Index {
        source,
        offset: 0,
        since: 0
    });
    let nanika_protocol::SourceChunk::Transcript { entries, .. } =
        conversation.read_source(&request).unwrap()
    else {
        panic!()
    };
    entries.into_iter().map(|entry| entry.message).collect()
}

#[test]
fn retry_connection_while_worker_running_requests_clean_restart() {
    let mut process = _ready_codex();
    process.session_event(nanika_extension_chat::session::SessionEvent::Finished {
        submission: 1,
        result: Err(std::io::Error::other("connection reset"))
    });
    let conversation = process._conversation.as_ref().unwrap();
    let submission = conversation
        .last_operation_submission()
        .map_or(1, |id| id.get() + 1);
    process.handle(Message::ViewEvent {
        request_id: "recover".into(),
        generation: 1,
        view_id: "conversation".into(),
        revision: conversation.revision,
        event: nanika_protocol::ViewEvent::Conversation {
            event: nanika_protocol::ConversationEvent::ActionInvoked {
                binding: conversation.binding().into(),
                submission_id: submission.try_into().unwrap(),
                action_id: "recover".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    });
    assert!(process._restarting);
    assert!(process.take_session_close());
    assert!(process.take_session_start().is_none());
    process.session_closed(None);
    assert!(process.take_session_start().is_some());
}

#[test]
fn filtered_entry_discovery_preserves_dirty_providers_flag() {
    let mut process = _codex_open_with_directory(Some(std::env::temp_dir()));
    process._entry_connecting = true;
    process._providers_dirty = true;
    process._begin_scan();
    assert!(process.take_discovery_request().is_some());
    let ticket = 77;
    process.started(ticket);
    process.complete(ticket, Ok(Vec::new()));
    assert!(
        process._providers_dirty,
        "filtered entry scan must keep _providers_dirty true for full switch-agent scan"
    );
}
