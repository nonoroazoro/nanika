use super::ChatConversation;
use crate::conversation_action::ConversationAction;
use nanika_extension_chat::session::{SessionCommand, SessionEvent};
use nanika_extension_chat::{
    Provider, ProviderCapabilities, ProviderMessage, ProviderSessionSnapshot, ProviderToolStatus,
    ProviderTurnOutcome
};
use nanika_protocol::{ConversationEvent, ConversationOperationState, TextChunk, TextRead, View};

trait _TranscriptStoreTestExt {
    fn len(&self) -> usize;
}

impl _TranscriptStoreTestExt for crate::transcript_store::TranscriptStore {
    fn len(&self) -> usize {
        self.messages().len()
    }
}

trait _ChatConversationTestExt {
    fn provider(&self) -> Provider;
    fn transcript(&self) -> &crate::transcript_store::TranscriptStore;
    fn modes(&self) -> &crate::chat_modes::ChatModes;
    fn history(&self) -> &crate::chat_history::ChatHistory;
    fn history_mut(&mut self) -> &mut crate::chat_history::ChatHistory;
    fn permissions(&self) -> &[crate::chat_permission::ChatPermission];
    fn operation(&self) -> Option<&nanika_protocol::ConversationOperation>;
    fn title(&self) -> &str;
    fn error(&self) -> Option<&str>;
    fn has_active_prompts(&self) -> bool;
    fn is_connecting(&self) -> bool;
    fn read(&self, read: &TextRead) -> Option<TextChunk>;
}

impl _ChatConversationTestExt for ChatConversation {
    fn provider(&self) -> Provider {
        self._provider
    }

    fn transcript(&self) -> &crate::transcript_store::TranscriptStore {
        &self._transcript
    }

    fn modes(&self) -> &crate::chat_modes::ChatModes {
        &self._modes
    }

    fn history(&self) -> &crate::chat_history::ChatHistory {
        &self._history
    }

    fn history_mut(&mut self) -> &mut crate::chat_history::ChatHistory {
        &mut self._history
    }

    fn permissions(&self) -> &[crate::chat_permission::ChatPermission] {
        &self._permissions
    }

    fn operation(&self) -> Option<&nanika_protocol::ConversationOperation> {
        self._submissions.operation()
    }

    fn title(&self) -> &str {
        &self._title
    }

    fn error(&self) -> Option<&str> {
        self._error.as_deref()
    }

    fn has_active_prompts(&self) -> bool {
        self._submissions.has_active_prompts()
    }

    fn is_connecting(&self) -> bool {
        self._connecting
    }

    fn read(&self, read: &TextRead) -> Option<TextChunk> {
        self._transcript.read(read)
    }
}

fn _conv() -> ChatConversation {
    ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full())
}

fn _history_conv() -> ChatConversation {
    let mut state = _conv();
    state._history_open = true;
    state
}

fn _native_conv(session: &str) -> ChatConversation {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new(session)),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
}

fn _send_message(
    state: &mut ChatConversation,
    session: &str,
    id: &str,
    role: nanika_protocol::ConversationMessageRole,
    text: &str,
    append: bool
) {
    state.receive(SessionEvent::Message {
        session: session.into(),
        message: ProviderMessage::new(id.into(), role, text.into()),
        append
    });
}

fn _send_tool(
    state: &mut ChatConversation,
    session: &str,
    id: &str,
    title: &str,
    status: ProviderToolStatus
) {
    let sanitized: String = title
        .chars()
        .filter(|ch| !ch.is_control())
        .take(256)
        .collect();
    let mut message = ProviderMessage::new(
        id.into(),
        nanika_protocol::ConversationMessageRole::Tool,
        sanitized
    );
    message.activity = true;
    message.status = Some(status);
    state.receive(SessionEvent::Message {
        session: session.into(),
        message,
        append: false
    });
}

#[test]
fn onboarding_preserves_retained_messages_without_configuration_controls() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    _send_message(
        &mut state,
        "native",
        "msg-1",
        nanika_protocol::ConversationMessageRole::Assistant,
        "Retained reply",
        true
    );
    state.choose_directory();
    let publication = state.publication();
    publication.validate().unwrap();
    assert!(publication.configuration_control().is_none());
    let View::Conversation { conversation } = publication else {
        panic!()
    };
    assert!(conversation.setup.is_some());
    assert_eq!(conversation.transcript.count, 1);
    assert_eq!(conversation.transcript.count, 1);
    assert_eq!(state.transcript().messages()[0].text, "Retained reply");
    assert!(
        state
            .event(ConversationEvent::TextSubmitted {
                binding: conversation.binding.clone(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "Report unavailable connection when submitted".into()
            })
            .is_ok()
    );
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Prompt { .. })
    ));
    assert!(
        conversation
            .actions
            .iter()
            .find(|action| action.id == "send")
            .unwrap()
            .enabled
    );
}

#[test]
fn login_and_native_errors_do_not_block_explicit_prompt_submission() {
    let mut state = _conv();
    for (index, account) in [
        Ok(nanika_extension_chat::ProviderAccount::Unknown),
        Ok(nanika_extension_chat::ProviderAccount::SignInRequired),
        Err(std::io::Error::other("Account request failed"))
    ]
    .into_iter()
    .enumerate()
    {
        state.receive(SessionEvent::Account(account));
        state.failed("Previous CLI request failed");
        let submission = (index as u32 + 1).try_into().unwrap();
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission,
                text: "Send this to the CLI".into()
            })
            .unwrap();
        assert!(matches!(
            state.commands.pop_front(),
            Some(SessionCommand::Prompt { .. })
        ));
    }
}

#[test]
fn failed_account_refresh_is_visible_without_disabling_send() {
    let mut state = _conv();
    state.receive(SessionEvent::Account(Ok(
        nanika_extension_chat::ProviderAccount::SignInRequired
    )));
    state.receive(SessionEvent::Account(Err(std::io::Error::other(
        "Unavailable"
    ))));
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "send" && action.enabled)
    );
    assert!(conversation.disabled_reason.is_none());
    assert_eq!(
        state.transcript().messages().back().unwrap().text,
        "Unavailable"
    );
    state
        .event(ConversationEvent::TextSubmitted {
            binding: conversation.binding.clone(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Try the CLI".into()
        })
        .unwrap();
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Prompt { .. })
    ));
}

#[test]
fn compact_context_keeps_full_execution_scope_in_details() {
    let mut state = _conv();
    let directory = std::env::temp_dir().join("workspace with spaces");
    state.context_mut().directory = Some(directory.clone());
    state.context_mut().policy = vec![nanika_protocol::ViewMetadata {
        copyable: None,
        title: nanika_protocol::message("context-sandbox", []),
        value: nanika_protocol::message("policy-workspace", []).into()
    }];
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    conversation.validate().unwrap();
    let summary = conversation.summary.clone().unwrap();
    assert_eq!(summary.len(), 1);
    assert_eq!(
        summary[0].value,
        directory.to_string_lossy().into_owned().into()
    );
    assert_eq!(
        conversation.metadata[0].value,
        directory.to_str().unwrap().into()
    );
    assert_eq!(
        conversation.metadata[3].value,
        nanika_protocol::message("policy-workspace", []).into()
    );
}

#[test]
fn unconfigured_context_has_no_unknown_summary_placeholders() {
    let mut state = _conv();
    assert!(state.context().summary(state.provider()).is_empty());
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(conversation.metadata.is_empty());
    state.context_mut().directory = Some(std::env::temp_dir().join("chosen folder"));
    let summary = state.context().summary(state.provider());
    assert_eq!(summary.len(), 1);
    assert_eq!(
        summary[0].value,
        std::env::temp_dir()
            .join("chosen folder")
            .to_string_lossy()
            .into_owned()
            .into()
    );
}

#[test]
fn native_settings_confirmation_preserves_active_work_and_rejects_another_session() {
    use nanika_extension_chat::{ProviderMode, ProviderModes};
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "hello".into()
        })
        .unwrap();
    let configured = |session: &str| SessionEvent::Configured {
        session: session.into(),
        config: None,
        modes: ProviderModes::new(
            "read-only",
            vec![ProviderMode::new("read-only", "Read-only")]
        ),
        metadata: Vec::new(),
        pending: false
    };
    state.receive(configured("other-session"));
    assert!(state.modes().state.is_none());
    state.receive(configured("native"));
    assert!(state.has_background_work());
    assert!(state.has_background_work());
    assert!(matches!(
        state.operation().unwrap().state,
        ConversationOperationState::Admitted {}
    ));
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "stop" && action.enabled)
    );
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "send" && action.enabled)
    );
}

#[test]
fn resolved_native_permission_removes_old_choices_without_authorizing_or_stopping_work() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering}
    };
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "hello".into()
        })
        .unwrap();
    let granted = Arc::new(AtomicBool::new(false));
    let observed = Arc::clone(&granted);
    state.receive(SessionEvent::Permission {
        description_key: "permission-command",
        labels: vec![nanika_protocol::message("permission-allow-once", [])],
        native_id: "native-approval-1".into(),
        request: Box::new(nanika_extension_chat::ProviderPermission {
            session_id: "native".into(),
            input: serde_json::json!({"command":"echo hello", "cwd":"/tmp"}),
            options: vec![nanika_extension_chat::ProviderPermissionOption {
                id: "accept".into(),
                name: "Allow once".into()
            }]
        }),
        responder: nanika_extension_chat::PermissionResponder::new(move |_| {
            observed.store(true, Ordering::Release);
            Ok(())
        })
    });
    assert_eq!(state.permissions().len(), 1);
    let old = state.permissions()[0].publication.clone();
    assert_eq!(
        old.description,
        nanika_protocol::message("permission-command", [])
    );
    assert_eq!(
        old.details.as_deref(),
        Some("command:\necho hello\n\ncwd:\n/tmp")
    );
    assert_eq!(
        old.options[0].title,
        nanika_protocol::message("permission-allow-once", [])
    );
    state.receive(SessionEvent::PermissionResolved {
        native_id: "unrelated".into()
    });
    assert_eq!(state.permissions().len(), 1);
    state.receive(SessionEvent::PermissionResolved {
        native_id: "native-approval-1".into()
    });
    assert!(state.permissions().is_empty());
    assert!(
        state
            .event(ConversationEvent::PermissionSelected {
                binding: state.binding().to_owned(),
                request_id: old.id,
                option_id: old.options[0].id.clone()
            })
            .is_err()
    );
    assert!(!granted.load(Ordering::Acquire));
    assert!(state.has_background_work());
}

#[test]
fn history_loading_and_empty_results_have_distinct_shared_states() {
    let mut state = _history_conv();
    for (loading, query, description) in [
        (true, "", "history-empty"),
        (false, "", "history-empty"),
        (false, "missing", "history-no-matches")
    ] {
        state.history_mut().loading = loading;
        state.history_mut().query = query.into();
        let view = state.publication();
        view.validate().unwrap();
        let View::List { list } = view else { panic!() };
        assert_eq!(list.total(), 0);
        assert_eq!(
            list.empty_loading,
            loading.then(|| nanika_protocol::message("history-loading", []))
        );
        assert_eq!(
            list.empty_description,
            nanika_protocol::message(description, [])
        );
    }
}

#[test]
fn history_failure_remains_visible_with_old_entries_and_retries_the_failed_page() {
    let mut state = _history_conv();
    state.history_mut().requested_cursor = Some("failed-page".into());
    state.history_mut().entries = serde_json::from_value(serde_json::json!([
        {"sessionId":"kept", "cwd":"/tmp", "title":"Kept conversation"}
    ]))
    .unwrap();
    state.receive(SessionEvent::History(Err(std::io::Error::other(
        "History error"
    ))));
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 2);
    assert_eq!(list.sections[0].items.last().unwrap().id, "history-error");
    state
        .view_event(nanika_protocol::ViewEvent::ActionInvoked {
            item_id: Some("history-error".into()),
            action_id: "retry-history".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::History { cursor: Some(cursor), .. }) if cursor == "failed-page")
    );
    assert!(!state.has_background_work());
    assert_eq!(state.history().entries.len(), 1);
}

#[test]
fn initial_restore_keeps_the_input_binding_for_text_entered_while_connecting() {
    let mut state = _conv();
    let binding = state.binding().to_owned();
    state.receive(SessionEvent::Loading {
        session: "saved".into()
    });
    state.receive(SessionEvent::Loaded {
        metadata: Vec::new(),
        directory: std::env::temp_dir(),
        session: "saved".into(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    assert_eq!(state.binding(), binding);
    assert_eq!(state.native_session(), Some("saved"));
}

#[test]
fn native_model_failure_keeps_conversation_and_confirmed_model_usable() {
    let option = serde_json::from_value(serde_json::json!({
        "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": "a", "options": [{ "value": "a", "name": "A" }, { "value": "b", "name": "B" }]
    })).unwrap();
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native").model_config(option)),
        std::env::temp_dir(),
        Vec::new()
    ));
    let binding = state.binding().to_owned();
    state
        .event(ConversationEvent::OptionSelected {
            binding: binding.clone(),
            control_id: "model".into(),
            submission_id: 1.try_into().unwrap(),
            value: "b".into()
        })
        .unwrap();
    // Each explicit choice reaches the provider, even before the first command is drained.
    state
        .event(ConversationEvent::OptionSelected {
            binding: binding.clone(),
            control_id: "model".into(),
            submission_id: 2.try_into().unwrap(),
            value: "a".into()
        })
        .unwrap();
    for expected in ["b", "a"] {
        assert!(
            matches!(state.commands.pop_front(), Some(SessionCommand::SetModel { config, value })
            if config == "model" && value == expected)
        );
    }
    state.receive(SessionEvent::Failed {
        operation: "configure",
        error: "Model selection expired".into()
    });
    assert_eq!(state.binding(), binding);
    assert!(!state.has_background_work());
    assert!(state.error().is_none());
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    let model = conversation
        .selects
        .iter()
        .find(|select| select.id == "model")
        .unwrap();
    assert_eq!(model.selected_value, "a");
    assert!(model.enabled);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "send" && action.enabled)
    );
    assert!(matches!(
        conversation.operation.clone().unwrap().state,
        ConversationOperationState::Failed { .. }
    ));
}

#[test]
fn failed_stop_preserves_work_until_native_completion() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Hello".into()
        })
        .unwrap();
    state.commands.pop_front();
    state.stop_failed("Command queue full");
    assert!(state.has_background_work());
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "stop" && action.enabled)
    );
    assert!(
        !conversation
            .actions
            .iter()
            .any(|action| action.id == "recover")
    );
    state.receive(SessionEvent::Finished {
        submission: 1,
        result: Ok(ProviderTurnOutcome::Completed)
    });
    assert!(!state.has_background_work());
    assert!(state.error().is_none());
}

#[test]
fn reopening_a_closed_route_refreshes_input_authority_without_replacing_native_work() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Hello".into()
        })
        .unwrap();
    state.commands.pop_front();
    state.open = false;
    state.reopen();
    assert_eq!(state.native_session(), Some("native"));
    assert!(state.has_background_work());
    assert_eq!(state.transcript().messages().len(), 1);
    assert!(
        state
            .event(ConversationEvent::ActionInvoked {
                binding: "codex-conversation".into(),
                submission_id: 2.try_into().unwrap(),
                action_id: "stop".into(),
                invocation: nanika_protocol::ActionInvocation::Default
            })
            .is_err()
    );
    state
        .event(ConversationEvent::ActionInvoked {
            binding: state.binding().to_owned(),
            submission_id: 1.try_into().unwrap(),
            action_id: "stop".into(),
            invocation: nanika_protocol::ActionInvocation::Default
        })
        .unwrap();
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Stop)
    ));
}

#[test]
fn streamed_revisions_revoke_old_reads_without_changing_binding_or_replaying_submission() {
    let mut state = _conv();
    state.publication().validate().unwrap();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    let submit = ConversationEvent::TextSubmitted {
        binding: "codex-conversation".into(),
        control_id: "composer".into(),
        submission_id: 1.try_into().unwrap(),
        text: "Hello".into()
    };
    state.event(submit.clone()).unwrap();
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Prompt { submission: 1, .. })
    ));
    assert_eq!(state.transcript().messages().len(), 1);
    _send_message(
        &mut state,
        "native",
        "reply",
        nanika_protocol::ConversationMessageRole::Assistant,
        "",
        true
    );
    let View::Conversation {
        conversation: before
    } = state.publication()
    else {
        panic!()
    };
    let before = _with_messages(&state, before);
    submit
        .validate_response(Some(&state.publication()))
        .unwrap();
    let document = &before.messages[1].document;
    let read = TextRead {
        document_id: document.id.clone(),
        revision: document.revision.clone(),
        index: 0
    };
    assert_eq!(state.read(&read).unwrap().value, "");
    state.open = false;
    _send_message(
        &mut state,
        "native",
        "reply",
        nanika_protocol::ConversationMessageRole::Assistant,
        "Reply 中文",
        true
    );
    state.receive(SessionEvent::Finished {
        submission: 1,
        result: Ok(ProviderTurnOutcome::Completed)
    });
    assert!(!state.open);
    assert!(state.read(&read).is_none());
    assert!(state.event(submit).is_err());
    let View::Conversation {
        conversation: after
    } = state.publication()
    else {
        panic!()
    };
    let after = _with_messages(&state, after);
    state.publication().validate().unwrap();
    assert_eq!(before.binding, after.binding);
    assert_eq!(before.transcript.id, after.transcript.id);
    assert!(matches!(
        after.operation.clone().unwrap().state,
        ConversationOperationState::Completed {}
    ));
    let document = &after.messages[1].document;
    assert_eq!(
        state
            .read(&TextRead {
                document_id: document.id.clone(),
                revision: document.revision.clone(),
                index: 0
            })
            .unwrap()
            .value,
        "Reply 中文"
    );
}

#[test]
fn other_session_updates_are_ignored_and_failed_dispatch_keeps_failure_acknowledgement() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    let event = ConversationEvent::TextSubmitted {
        binding: "codex-conversation".into(),
        control_id: "composer".into(),
        submission_id: 1.try_into().unwrap(),
        text: "Hello".into()
    };
    state.event(event.clone()).unwrap();
    state.commands.pop_front();
    _send_message(
        &mut state,
        "other",
        "foreign-1",
        nanika_protocol::ConversationMessageRole::Assistant,
        "foreign",
        true
    );
    assert_eq!(state.transcript().messages().len(), 1);
    assert_eq!(state.transcript().messages().back().unwrap().text, "Hello");
    state.failed("queue disconnected");
    let view = state.publication();
    view.validate().unwrap();
    event.validate_response(Some(&view)).unwrap();
    let View::Conversation { conversation } = view else {
        panic!()
    };
    assert!(matches!(
        conversation.operation.clone().unwrap().state,
        ConversationOperationState::Failed { .. }
    ));
    let enabled: Vec<_> = conversation
        .actions
        .iter()
        .filter(|action| action.enabled)
        .map(|action| action.id.as_str())
        .collect();
    assert_eq!(enabled, ["send", "rename", "new", "history", "providers"]);
    assert!(state.commands.is_empty());
    // An operation error is not proof that the worker closed. History can recover
    // a rejected restore, but the terminal disconnect must revoke that route.
    state.disconnected("worker closed");
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    let enabled: Vec<_> = conversation
        .actions
        .iter()
        .filter(|action| action.enabled)
        .map(|action| action.id.as_str())
        .collect();
    assert_eq!(enabled, ["send", "rename", "new", "history", "providers"]);
}

#[test]
fn rename_is_not_a_prompt_and_native_failure_preserves_title_and_messages() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "rename".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Renamed".into()
        })
        .unwrap();
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Rename { submission: 1, .. })
    ));
    assert!(state.transcript().messages().is_empty());
    state.receive(SessionEvent::Renamed {
        submission: 1,
        title: "Renamed".into(),
        result: Err(std::io::Error::other("native failure"))
    });
    assert_eq!(state.title(), "Codex");
    state.publication().validate().unwrap();
}

#[test]
fn loading_commits_replay_only_after_native_success_and_never_opens_hidden_presentation() {
    use nanika_extension_chat::ProviderSessionSnapshot;
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("original")),
        std::env::temp_dir(),
        Vec::new()
    ));
    _send_message(
        &mut state,
        "original",
        "keep-1",
        nanika_protocol::ConversationMessageRole::User,
        "Keep me",
        false
    );
    for success in [false, true] {
        state.open = false;
        state.receive(SessionEvent::Loading {
            session: "restored".into()
        });
        for (role, id, text) in [
            (
                nanika_protocol::ConversationMessageRole::User,
                "replay-q",
                "Question"
            ),
            (
                nanika_protocol::ConversationMessageRole::Assistant,
                "replay-a",
                "Answer"
            )
        ] {
            _send_message(&mut state, "restored", id, role, text, true);
        }
        assert_eq!(state.transcript().messages()[0].text, "Keep me");
        state.receive(SessionEvent::Loaded {
            metadata: Vec::new(),
            directory: std::env::temp_dir(),
            session: "restored".into(),
            result: if success {
                Ok(Box::new(ProviderSessionSnapshot::default()))
            } else {
                Err(std::io::Error::other("Invalid parameters"))
            }
        });
        assert!(!state.open);
        if success {
            assert_eq!(state.native_session(), Some("restored"));
            assert_eq!(state.transcript().messages()[0].text, "Question");
            assert_eq!(state.transcript().messages()[1].text, "Answer");
        } else {
            assert_eq!(state.native_session(), Some("original"));
            assert_eq!(state.transcript().messages()[0].text, "Keep me");
        }
        state.publication().validate().unwrap();
    }
}

#[test]
fn active_turn_keeps_navigation_available_without_finishing_work() {
    for action_id in ["new", "history", "providers"] {
        let mut state = _conv();
        state.receive(SessionEvent::Created(
            Box::new(ProviderSessionSnapshot::new("native")),
            std::env::temp_dir(),
            Vec::new()
        ));
        let binding = state.binding().to_owned();
        state
            .event(ConversationEvent::TextSubmitted {
                binding: binding.clone(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "Working".into()
            })
            .unwrap();
        let _ = state.commands.pop_front();
        state
            .event(ConversationEvent::ActionInvoked {
                binding,
                submission_id: 2.try_into().unwrap(),
                action_id: action_id.into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        assert!(state.has_background_work());
        assert_eq!(state.native_session(), Some("native"));
        assert!(!matches!(
            state.commands.front(),
            Some(SessionCommand::Stop)
        ));
    }
}

#[test]
fn native_tool_status_keeps_identity_and_assistant_text_across_interleaved_updates() {
    use nanika_protocol::ConversationMessageRole;
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    _send_message(
        &mut state,
        "native",
        "m-before",
        nanika_protocol::ConversationMessageRole::Assistant,
        "Before",
        true
    );
    _send_tool(
        &mut state,
        "native",
        "read-1",
        "Read fixture",
        nanika_extension_chat::ProviderToolStatus::InProgress
    );
    _send_message(
        &mut state,
        "native",
        "m-after",
        nanika_protocol::ConversationMessageRole::Assistant,
        "After",
        true
    );
    let tool_id = state.transcript().messages()[1].id;
    let document = state.transcript().messages()[1].index.document.clone();
    _send_tool(
        &mut state,
        "native",
        "read-1",
        "Read fixture",
        nanika_extension_chat::ProviderToolStatus::Completed
    );
    assert_eq!(state.transcript().len(), 3);
    assert_eq!(state.transcript().messages()[0].text, "Before");
    assert_eq!(state.transcript().messages()[1].id, tool_id);
    assert_eq!(state.transcript().messages()[1].index.document, document);
    assert_eq!(
        state.transcript().messages()[1].role,
        ConversationMessageRole::Tool
    );
    assert_eq!(
        state.transcript().messages()[1]
            .tool
            .as_ref()
            .unwrap()
            .status,
        nanika_extension_chat::ProviderToolStatus::Completed
    );
    assert_eq!(state.transcript().messages()[2].text, "After");
    _send_tool(
        &mut state,
        "other",
        "read-1",
        "Read fixture",
        nanika_extension_chat::ProviderToolStatus::Failed
    );
    assert_eq!(
        state.transcript().messages()[1]
            .tool
            .as_ref()
            .unwrap()
            .status,
        nanika_extension_chat::ProviderToolStatus::Completed
    );
    state.publication().validate().unwrap();
}

#[test]
fn replayed_tools_retain_identity_and_accept_updates_to_early_records() {
    let mut state = _conv();
    state.receive(SessionEvent::Loading {
        session: "restored".into()
    });
    let initial_revision = state.revision();
    for index in 0..70 {
        _send_tool(
            &mut state,
            "restored",
            &format!("tool-{index}"),
            &format!("{}\u{0000}", "测".repeat(300)),
            ProviderToolStatus::Completed
        );
    }
    assert_eq!(state.revision(), initial_revision);
    assert_eq!(state.transcript_source().count, 0);
    _send_tool(
        &mut state,
        "restored",
        "tool-0",
        "Late",
        ProviderToolStatus::Failed
    );
    assert_eq!(state.transcript_source().count, 0);
    state.receive(SessionEvent::Loaded {
        metadata: Vec::new(),
        directory: std::env::temp_dir(),
        session: "restored".into(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    assert_eq!(state.transcript().messages().len(), 70);
    assert!(state.transcript().messages()[0].text.equals("Late"));
    assert_eq!(
        state.transcript().messages()[0]
            .tool
            .as_ref()
            .unwrap()
            .status,
        ProviderToolStatus::Failed
    );
    assert!(
        state.transcript().messages().iter().all(|message| !message
            .text
            .read_all()
            .unwrap()
            .contains('\0'))
    );
    state.publication().validate().unwrap();
}

#[test]
fn native_titles_commit_with_restored_session_and_ignore_other_session_updates() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("original")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state.receive(SessionEvent::Loading {
        session: "restored".into()
    });
    state.receive(SessionEvent::Title {
        session: "restored".into(),
        title: Some("Native restored title".into())
    });
    assert_eq!(state.title(), "Codex");
    state.receive(SessionEvent::Loaded {
        metadata: Vec::new(),
        directory: std::env::temp_dir(),
        session: "restored".into(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    assert_eq!(state.title(), "Native restored title");
    state.receive(SessionEvent::Title {
        session: "original".into(),
        title: Some("Wrong session".into())
    });
    assert_eq!(state.title(), "Native restored title");
    state.receive(SessionEvent::Title {
        session: "restored".into(),
        title: Some(format!("{}\u{0000}", "字".repeat(300)))
    });
    assert_eq!(state.title().chars().count(), 256);
    assert_eq!(state.title().chars().count(), 256);
    state.receive(SessionEvent::Title {
        session: "restored".into(),
        title: None
    });
    assert_eq!(state.title(), "Codex");
    state.publication().validate().unwrap();
}

#[test]
fn cancelled_turn_marks_unfinished_tools_interrupted_without_rewriting_native_status() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    _send_tool(
        &mut state,
        "native",
        "sleep",
        "sleep 30",
        ProviderToolStatus::InProgress
    );
    state.receive(SessionEvent::Finished {
        submission: 1,
        result: Ok(ProviderTurnOutcome::Cancelled)
    });
    let tool = state
        .transcript()
        .messages()
        .back()
        .unwrap()
        .tool
        .as_ref()
        .unwrap();
    assert!(tool.interrupted);
    assert_eq!(
        tool.status,
        nanika_extension_chat::ProviderToolStatus::InProgress
    );
    let publication = state.transcript().messages().back().unwrap().publication();
    assert!(publication.interrupted);
    assert_eq!(
        tool.label(),
        nanika_protocol::message("tool-interrupted", [])
    );
    let View::Conversation { conversation } = state.publication() else {
        panic!("expected conversation view");
    };
    let stop = conversation
        .actions
        .iter()
        .find(|action| action.id == "stop")
        .unwrap();
    assert_eq!(stop.role, Some(nanika_protocol::ActionRole::Stop));
    _send_tool(
        &mut state,
        "native",
        "sleep",
        "sleep 30",
        ProviderToolStatus::Completed
    );
    assert!(
        !state
            .transcript()
            .messages()
            .back()
            .unwrap()
            .publication()
            .interrupted
    );
    assert_eq!(
        state
            .transcript()
            .messages()
            .back()
            .unwrap()
            .tool
            .as_ref()
            .unwrap()
            .label(),
        nanika_protocol::message("tool-completed", [])
    );
}

#[test]
fn mode_selection_waits_for_native_result_and_failure_keeps_previous_mode() {
    use nanika_extension_chat::{ProviderMode, ProviderModes};
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(
            ProviderSessionSnapshot::new("native").modes(ProviderModes::new(
                "workspace-write",
                vec![
                    ProviderMode::new("read-only", "Read-only"),
                    ProviderMode::new("workspace-write", "Workspace access"),
                ]
            ))
        ),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            submission_id: 1.try_into().unwrap(),
            control_id: "composer".into(),
            text: "/permissions".into()
        })
        .unwrap();
    assert_eq!(state.child_view(), Some("modes"));
    let View::List { list } = state.publication() else {
        panic!()
    };
    state
        .view_event(nanika_protocol::ViewEvent::ActionInvoked {
            item_id: Some(list.sections[0].items[0].id.clone()),
            action_id: "select-mode".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    assert!(state.child_view().is_none());
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::SetMode { mode }) if mode == "read-only")
    );
    assert_eq!(
        state
            .modes()
            .state
            .as_ref()
            .unwrap()
            .current_mode_id
            .to_string(),
        "workspace-write"
    );
    state.receive(SessionEvent::Failed {
        operation: "configure",
        error: "Mode selection expired".into()
    });
    assert_eq!(
        state
            .modes()
            .state
            .as_ref()
            .unwrap()
            .current_mode_id
            .to_string(),
        "workspace-write"
    );
    state.receive(SessionEvent::Configured {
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
    assert!(state.modes().pending);
    assert_eq!(
        state
            .modes()
            .state
            .as_ref()
            .unwrap()
            .current_mode_id
            .to_string(),
        "read-only"
    );
    state.publication().validate().unwrap();
}

#[test]
fn rejected_restore_keeps_history_and_explicit_sends_available() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    _send_message(
        &mut state,
        "native",
        "orig-1",
        nanika_protocol::ConversationMessageRole::User,
        "Keep the original transcript",
        false
    );
    let binding = state.binding().to_owned();
    for submission in 1..=3 {
        state.receive(SessionEvent::Loading {
            session: "occupied".into()
        });
        state.receive(SessionEvent::Loaded {
            session: "occupied".into(),
            directory: std::env::temp_dir(),
            metadata: Vec::new(),
            result: Err(std::io::Error::other(
                "thread occupied already has an active writer"
            ))
        });
        assert_eq!(state.native_session(), Some("native"));
        assert_eq!(state.binding(), binding);
        assert_eq!(
            state.transcript().messages()[0].text,
            "Keep the original transcript"
        );
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert!(
            conversation
                .actions
                .iter()
                .any(|action| action.id == "history" && action.enabled)
        );
        assert!(
            conversation
                .actions
                .iter()
                .any(|action| action.id == "send" && action.enabled)
        );
        state
            .event(ConversationEvent::ActionInvoked {
                binding: binding.clone(),
                submission_id: submission.try_into().unwrap(),
                action_id: "history".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        if submission == 1 {
            assert!(matches!(
                state.commands.pop_front(),
                Some(SessionCommand::History { cursor: None, .. })
            ));
        } else {
            assert!(matches!(
                state.commands.pop_front(),
                Some(SessionCommand::History { .. })
            ));
            let View::List { list } = state.publication() else {
                panic!()
            };
            assert!(
                list.empty_loading.is_none(),
                "Conversation failure must not invalidate cached history"
            );
        }
        state.receive(SessionEvent::History(Ok(Box::new(
            nanika_extension_chat::ProviderHistoryPage::new(Vec::new())
        ))));
        state.close_child("history");
    }
    state
        .event(ConversationEvent::TextSubmitted {
            binding,
            control_id: "composer".into(),
            submission_id: 4.try_into().unwrap(),
            text: "Active prompt".into()
        })
        .unwrap();
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "history" && action.enabled)
    );
}

#[test]
fn recovery_failure_settles_the_operation_and_success_retains_input_authority() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    let binding = state.binding().to_owned();
    state.failed("connection reset by peer");
    for submission in 1..=2 {
        let action = state
            .event(ConversationEvent::ActionInvoked {
                binding: binding.clone(),
                submission_id: submission.try_into().unwrap(),
                action_id: "recover".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        assert_eq!(action, ConversationAction::RetryConnection);
        state.state_pending();
        state.receive(SessionEvent::Loading {
            session: "native".into()
        });
        state.receive(SessionEvent::Loaded {
            session: "native".into(),
            directory: std::env::temp_dir(),
            metadata: Vec::new(),
            result: if submission == 1 {
                Err(std::io::Error::other("connection reset by peer"))
            } else {
                Ok(Box::new(
                    nanika_extension_chat::ProviderSessionSnapshot::default()
                ))
            }
        });
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        let operation = conversation.operation.clone().unwrap();
        assert_eq!(operation.submission_id.get(), submission);
        if submission == 1 {
            assert!(matches!(
                operation.state,
                ConversationOperationState::Failed { .. }
            ));
        } else {
            assert!(matches!(
                operation.state,
                ConversationOperationState::Completed {}
            ));
        }
        assert!(
            conversation
                .actions
                .iter()
                .any(|action| { action.id == "send" && action.enabled })
        );
        assert_eq!(state.native_session(), Some("native"));
        assert_eq!(state.binding(), binding);
        assert!(state.commands.is_empty());
    }
    state
        .event(ConversationEvent::TextSubmitted {
            binding,
            control_id: "composer".into(),
            submission_id: 3.try_into().unwrap(),
            text: "Explicit next prompt".into()
        })
        .unwrap();
    assert!(matches!(
        state.commands.pop_front(),
        Some(SessionCommand::Prompt { submission: 3, text }) if text.text() == "Explicit next prompt"
    ));
}

#[test]
fn selected_model_summary_stays_replaced_by_the_model_selector() {
    let mut state = _conv();
    let options: nanika_extension_chat::ProviderSelect =
        serde_json::from_value(serde_json::json!({
            "id": "model", "name": "Model", "category": "model", "type": "select",
            "currentValue": "model-a", "options": [{"value": "model-a", "name": "Model A"}]
        }))
        .unwrap();
    let modes = nanika_extension_chat::ProviderModes::new(
        "read-only",
        vec![nanika_extension_chat::ProviderMode::new(
            "read-only",
            "Read-only"
        )]
    );
    state.receive(SessionEvent::Created(
        Box::new(
            ProviderSessionSnapshot::new("native")
                .model_config(options.clone())
                .modes(modes.clone())
        ),
        std::env::temp_dir(),
        Vec::new()
    ));
    for pending in [true, false] {
        state.receive(SessionEvent::Configured {
            session: "native".into(),
            config: Some(options.clone()),
            modes: modes.clone(),
            metadata: Vec::new(),
            pending
        });
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert_eq!(conversation.selects[0].summary_index, Some(1));
        state.publication().validate().unwrap();
    }
}

#[test]
fn history_scroll_appends_without_pagination_rows_or_replacing_collection() {
    let mut state = _history_conv();
    let page = |id: &str, cursor: Option<&str>| {
        SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({
                "sessions": [{"sessionId": id, "cwd":"/tmp", "title":id}], "nextCursor":cursor
            }))
            .unwrap()
        )))
    };
    state.receive(page("first", Some("cursor-1")));
    let View::List { list: first } = state.publication() else {
        panic!()
    };
    assert!(first.has_more);
    assert!(
        first.sections[0]
            .items
            .iter()
            .all(|item| item.actions.iter().all(|action| action.id != "next"))
    );
    let event = nanika_protocol::ViewEvent::ListRangeChanged {
        collection_id: first.collection_id.clone(),
        offset: 0,
        count: 50.try_into().unwrap()
    };
    state.view_event(event.clone()).unwrap();
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::History { cursor:Some(cursor), query }) if cursor == "cursor-1" && query.is_empty())
    );
    event.validate_response(Some(&state.publication())).unwrap();
    state.receive(page("second", None));
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.collection_id, first.collection_id);
    assert_eq!(list.total(), 2);
    assert_eq!(list.sections[0].items[0], first.sections[0].items[0]);
    assert!(!list.has_more);
}

#[test]
fn history_search_coalesces_input_and_rejects_previous_query_results() {
    let mut state = _history_conv();
    state.history_mut().entries.push(
        serde_json::from_value(
            serde_json::json!({"sessionId":"visible", "cwd":"/tmp", "title":"Keep visible"})
        )
        .unwrap()
    );
    let collection = state.history().collection;
    for query in ["first query", "global title"] {
        state
            .view_event(nanika_protocol::ViewEvent::SearchChanged {
                text: query.into(),
                minimum_items: 30.try_into().unwrap()
            })
            .unwrap();
    }
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::History { query, cursor:None }) if query == "first query")
    );
    state.receive(SessionEvent::History(Ok(Box::new(
        serde_json::from_value(
            serde_json::json!({"sessions":[{"sessionId":"old", "cwd":"/tmp", "title":"stale"}]})
        )
        .unwrap()
    ))));
    assert_eq!(state.history().entries.len(), 1);
    assert_eq!(state.history().entries[0].session_id.to_string(), "visible");
    assert_eq!(state.history().collection, collection);

    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::History { query, cursor:None }) if query == "global title")
    );
    state.receive(SessionEvent::History(Ok(Box::new(serde_json::from_value(serde_json::json!({"sessions":[{"sessionId":"match", "cwd":"/tmp", "title":"CLI decides matching"}]})).unwrap()))));
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(state.history().entries[0].session_id.to_string(), "match");
    assert_ne!(state.history().collection, collection);
    assert_eq!(
        list.total(),
        1,
        "Never apply a second local search filter to native results"
    );
}

#[test]
fn slash_rename_uses_native_rename_without_creating_a_prompt() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    state
        .event(ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            submission_id: 1.try_into().unwrap(),
            control_id: "composer".into(),
            text: "/rename New title".into()
        })
        .unwrap();
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::Rename { title, .. }) if title == "New title")
    );
    assert!(state.transcript().messages().is_empty());
    assert!(!state.has_active_prompts());
    assert!(state.has_background_work());
}

#[test]
fn reopening_history_refreshes_without_a_visible_loader() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    for submission in [1u32, 2] {
        state
            .event(ConversationEvent::ActionInvoked {
                binding: state.binding().to_owned(),
                submission_id: submission.try_into().unwrap(),
                action_id: "history".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        if submission == 1 {
            assert!(matches!(
                state.commands.pop_front(),
                Some(SessionCommand::History { .. })
            ));
            state.receive(SessionEvent::History(Ok(Box::new(
                nanika_extension_chat::ProviderHistoryPage::new(Vec::new())
            ))));
        } else {
            assert!(matches!(
                state.commands.pop_front(),
                Some(SessionCommand::History { .. })
            ));
            let View::List { list } = state.publication() else {
                panic!()
            };
            assert!(list.empty_loading.is_none());
        }
        state.close_child("history");
    }
}

#[test]
fn cli_errors_are_ordered_messages_and_never_composer_guidance() {
    let mut state = _conv();
    for submission in 1..=2 {
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: "hello".into()
            })
            .unwrap();
        state.commands.pop_front();
        state.receive(SessionEvent::Finished {
            submission,
            result: Err(std::io::Error::other("401 Unauthorized\nCLI response"))
        });
        state.failed("401 Unauthorized\nCLI response");
    }
    assert_eq!(state.transcript().messages().len(), 4);
    for (index, message) in state.transcript().messages().iter().enumerate() {
        assert_eq!(
            message.role,
            if index % 2 == 0 {
                nanika_protocol::ConversationMessageRole::User
            } else {
                nanika_protocol::ConversationMessageRole::System
            }
        );
    }
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(conversation.disabled_reason.is_none());
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "send" && action.enabled)
    );
    assert_eq!(
        conversation.messages[1].severity,
        Some(nanika_protocol::ConversationMessageSeverity::Error)
    );
    assert!(conversation.messages[0].severity.is_none());
    assert_eq!(
        state.transcript().messages()[1].text,
        "401 Unauthorized\nCLI response"
    );
}

#[test]
fn connected_draft_finishes_loading_without_a_native_thread() {
    for reset in [false, true] {
        let mut state = _conv();
        state.reconnecting();
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert!(conversation.loading.is_some());
        state.receive(SessionEvent::Draft {
            directory: std::env::temp_dir(),
            reset
        });
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert!(state.native_session().is_none());
        assert!(conversation.loading.is_none());
        assert!(!conversation.working);
        assert!(
            conversation
                .actions
                .iter()
                .any(|action| action.id == "send" && action.enabled)
        );
    }
}

#[test]
fn failed_connection_finishes_loading_and_publishes_the_error() {
    let mut state = _conv();
    state.discovering();
    state.reconnect_failed(nanika_protocol::message(
        "error-conversation-provider-unavailable",
        []
    ));
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(conversation.loading.is_none());
    assert_eq!(
        conversation.messages.last().unwrap().severity,
        Some(nanika_protocol::ConversationMessageSeverity::Error)
    );
}

#[test]
fn unsent_draft_exposes_model_selection_without_a_thread() {
    let mut state = _conv();
    state.receive(SessionEvent::Draft {
        directory: std::env::temp_dir(),
        reset: false
    });
    state.receive(SessionEvent::DraftConfigured {
        config: serde_json::from_value(serde_json::json!({
            "id":"model", "name":"Model", "category":"model", "type":"select", "currentValue":"a",
            "options":[{"value":"a","name":"Model A"},{"value":"b","name":"Model B"}]
        }))
        .unwrap()
    });
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(state.native_session().is_none());
    assert_eq!(conversation.selects.len(), 1);
    assert!(conversation.selects[0].enabled);
    assert_eq!(conversation.selects[0].selected_value, "a");
}

#[test]
fn leaving_pending_history_keeps_parent_actions_available_and_reuses_the_request() {
    let mut state = _conv();
    state.receive(SessionEvent::Draft {
        directory: std::env::temp_dir(),
        reset: false
    });
    for submission in [1u32, 2] {
        state
            .event(ConversationEvent::ActionInvoked {
                binding: state.binding().to_owned(),
                submission_id: submission.try_into().unwrap(),
                action_id: "history".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        if submission == 1 {
            assert!(matches!(
                state.commands.pop_front(),
                Some(SessionCommand::History { .. })
            ));
        } else {
            assert!(state.commands.is_empty());
        }
        state.close_child("history");
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        for id in ["new", "history"] {
            assert!(
                conversation
                    .actions
                    .iter()
                    .find(|action| action.id == id)
                    .unwrap()
                    .enabled
            );
        }
        assert!(state.history().loading);
        assert!(!state.has_background_work());
    }
    state
        .event(ConversationEvent::ActionInvoked {
            binding: state.binding().to_owned(),
            submission_id: 3.try_into().unwrap(),
            action_id: "new".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    state.commands.pop_front();
    let operation = state.operation().cloned();
    state.receive(SessionEvent::History(Ok(Box::new(
        nanika_extension_chat::ProviderHistoryPage::new(Vec::new())
    ))));
    assert_eq!(
        state.operation().cloned(),
        operation,
        "late history must not finish an unrelated operation"
    );
}

#[test]
fn consecutive_input_preserves_every_command_and_disconnect_never_replays_unsent_input() {
    let mut state = _conv();
    for (submission, text) in [(1, "first"), (2, "second")] {
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: text.into()
            })
            .unwrap();
    }
    assert_eq!(state.commands.len(), 2);
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::Prompt { submission: 1, text }) if text.text() == "first")
    );
    state.disconnected("Transport closed before second input was dispatched");
    assert!(state.commands.is_empty());
    assert!(
        state
            .transcript()
            .messages()
            .iter()
            .any(|message| message.text == "second")
    );
    assert!(
        state
            .transcript()
            .messages()
            .iter()
            .any(|message| message.text == "Transport closed before second input was dispatched")
    );
}

#[test]
fn explained_errors_preserve_raw_diagnostics_and_do_not_block_input() {
    let mut state = _conv();
    let raw = "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer";
    state.failed(raw);
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert!(conversation.messages.last().unwrap().explanation.is_some());
    assert!(
        conversation
            .messages
            .last()
            .unwrap()
            .details
            .as_ref()
            .unwrap()
            .timestamp
            .is_some()
    );
    assert_eq!(state.transcript().messages().back().unwrap().text, raw);
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "send" && action.enabled)
    );
    state.failed("unknown native failure");
    assert!(
        state
            .transcript()
            .messages()
            .back()
            .unwrap()
            .explanation
            .is_none()
    );
    assert_eq!(
        state.transcript().messages().back().unwrap().text,
        "unknown native failure"
    );
}

#[test]
fn composer_placeholder_supplies_the_selected_provider_name() {
    for provider in nanika_extension_chat::Provider::ALL {
        let state = ChatConversation::new(provider, 0, ProviderCapabilities::minimal());
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert_eq!(
            conversation.composer.placeholder,
            nanika_protocol::message(
                "conversation-placeholder",
                [("provider".into(), provider.name().into())]
            )
        );
    }
}

// Failure-isolation regressions from the lifecycle audit.
#[test]
fn pending_prompt_survives_previous_completion() {
    let mut state = _conv();
    for submission in 1..=2 {
        state
            .event(ConversationEvent::TextSubmitted {
                binding: "codex-conversation".into(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: format!("prompt {submission}")
            })
            .unwrap();
    }
    state.receive(SessionEvent::Finished {
        submission: 1,
        result: Ok(nanika_extension_chat::ProviderTurnOutcome::Completed)
    });
    assert!(
        state.has_background_work(),
        "The second accepted prompt has not completed"
    );
}

#[test]
fn reopened_binding_does_not_collide_with_another_owner() {
    let mut state = _conv();
    let other = state.fresh_draft(std::env::temp_dir(), 2);
    state.open = false;
    state.reopen();
    let View::Conversation {
        conversation: first
    } = state.publication()
    else {
        panic!()
    };
    let first = _with_messages(&state, first);
    let View::Conversation {
        conversation: second
    } = other.publication()
    else {
        panic!()
    };
    assert_ne!(first.binding, second.binding);
}

#[test]
fn pending_rename_survives_navigation() {
    let mut state = _conv();
    state
        .event(ConversationEvent::TextSubmitted {
            binding: "codex-conversation".into(),
            control_id: "rename".into(),
            submission_id: 1.try_into().unwrap(),
            text: "pending rename".into()
        })
        .unwrap();
    state.commands.pop_front();
    assert!(
        state.has_background_work(),
        "The accepted native rename has not replied"
    );
}

#[test]
fn command_failure_and_old_route_completions_do_not_settle_other_work() {
    let mut state = _conv();
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "first".into()
        })
        .unwrap();
    let first = match state.commands.pop_front().unwrap() {
        SessionCommand::Prompt { submission, .. } => submission,
        _ => panic!()
    };
    state.open = false;
    state.reopen();
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "second".into()
        })
        .unwrap();
    let second = state.commands.pop_front().unwrap();
    assert!(matches!(&second, SessionCommand::Prompt { submission, .. } if *submission != first));
    state.command_failed(second, "Command transport full");
    assert!(state.has_background_work());
    assert!(matches!(
        state.operation().unwrap().state,
        ConversationOperationState::Failed { .. }
    ));
    state.receive(SessionEvent::Finished {
        submission: first,
        result: Ok(ProviderTurnOutcome::Completed)
    });
    assert!(!state.has_background_work());
    assert!(matches!(
        state.operation().unwrap().state,
        ConversationOperationState::Failed { .. }
    ));
}

#[test]
fn native_startup_restore_and_failure_do_not_close_open_history() {
    for restored in [false, true] {
        let mut state = _conv();
        state
            .event(ConversationEvent::ActionInvoked {
                binding: state.binding().to_owned(),
                submission_id: 1.try_into().unwrap(),
                action_id: "history".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .unwrap();
        if restored {
            state.receive(SessionEvent::Loading {
                session: "restored".into()
            });
            state.receive(SessionEvent::Loaded {
                session: "restored".into(),
                directory: std::env::temp_dir(),
                metadata: Vec::new(),
                result: Ok(Box::new(
                    nanika_extension_chat::ProviderSessionSnapshot::default()
                ))
            });
        } else {
            state.receive(SessionEvent::Draft {
                directory: std::env::temp_dir(),
                reset: false
            });
        }
        assert_eq!(state.child_view(), Some("history"));
        assert!(state.history().loading);
        state.disconnected("Native worker closed");
        assert_eq!(state.child_view(), Some("history"));
        assert!(state.history().loading);
        assert!(matches!(state.publication(), View::List { .. }));
    }
}

#[test]
fn retry_is_only_offered_for_transient_failures_and_account_loading_settles() {
    for (error, retry) in [
        ("connection reset by peer", true),
        ("permission denied", false),
        ("thread native already has an active writer", false)
    ] {
        let mut state = _conv();
        state.disconnected(error);
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        let conversation = _with_messages(&state, conversation);
        assert_eq!(
            conversation
                .actions
                .iter()
                .any(|action| action.id == "recover"),
            retry
        );
        assert!(state.context().account.is_some());
    }
}

#[test]
fn restored_native_directory_replaces_unknown_context() {
    let mut state = _conv();
    let directory = std::env::temp_dir();
    state.receive(SessionEvent::Loading {
        session: "restored".into()
    });
    state.receive(SessionEvent::Loaded {
        session: "restored".into(),
        directory: directory.clone(),
        metadata: Vec::new(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    assert_eq!(state.context().directory, Some(directory));
    assert!(!state.is_connecting());
}

#[test]
fn history_filters_cached_rows_while_publishing_pending_cli_search() {
    let mut state = _history_conv();
    state.history_mut().loaded = true;
    state.history_mut().entries = serde_json::from_value(serde_json::json!([
        {"sessionId":"one", "cwd":"/project-one", "title":"One project"},
        {"sessionId":"two", "cwd":"/project-two", "title":"Two project"}
    ]))
    .unwrap();
    state
        .view_event(nanika_protocol::ViewEvent::SearchChanged {
            text: "Two".into(),
            minimum_items: 30.try_into().unwrap()
        })
        .unwrap();
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 1);
    assert!(list.empty_loading.is_some());
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::History { query, .. }) if query == "Two")
    );
    let id = list.sections[0].items[0].id.clone();
    state
        .view_event(nanika_protocol::ViewEvent::ActionInvoked {
            item_id: Some(id),
            action_id: "load".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    assert!(
        matches!(state.commands.pop_front(), Some(SessionCommand::Load {session, directory}) if session == "two" && directory == std::path::Path::new("/project-two"))
    );
}

#[test]
fn history_refresh_retains_rows_after_send_and_across_new_sessions() {
    let mut state = _conv();
    state.history_mut().loaded = true;
    state.history_mut().entries = serde_json::from_value(serde_json::json!([
        {"sessionId":"one", "cwd":"/project-one", "title":"One project"}
    ]))
    .unwrap();
    state
        .event(ConversationEvent::TextSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "hello".into()
        })
        .unwrap();
    state.commands.clear();
    state
        .event(ConversationEvent::ActionInvoked {
            binding: state.binding().to_owned(),
            submission_id: 2.try_into().unwrap(),
            action_id: "history".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 1);
    assert!(list.empty_loading.is_none());
    assert!(state.history().loading);
    let mut draft = state.fresh_draft(std::env::temp_dir(), 2);
    state.transfer_history(&mut draft);
    assert!(draft.history().loading);
    draft.close_history();
    draft
        .event(ConversationEvent::ActionInvoked {
            binding: draft.binding().to_owned(),
            submission_id: 1.try_into().unwrap(),
            action_id: "history".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    let View::List { list } = draft.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 1);
    assert!(list.empty_loading.is_none());
    draft.receive(SessionEvent::History(Err(std::io::Error::other(
        "network unavailable"
    ))));
    assert_eq!(draft.history().entries.len(), 1);
    assert!(draft.history().loaded);
}

#[test]
fn restored_questions_keep_native_identity_and_adjacent_same_role_messages() {
    let mut state = _conv();
    state.receive(SessionEvent::Loading {
        session: "saved".into()
    });
    for id in ["question-one", "question-two", "question-three"] {
        _send_message(
            &mut state,
            "saved",
            id,
            nanika_protocol::ConversationMessageRole::User,
            "Identical text must not determine identity",
            true
        );
    }
    state.receive(SessionEvent::Loaded {
        metadata: Vec::new(),
        directory: std::env::temp_dir(),
        session: "saved".into(),
        result: Ok(Box::new(
            nanika_extension_chat::ProviderSessionSnapshot::default()
        ))
    });
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    assert_eq!(
        conversation
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        ["question-one", "question-two", "question-three"]
    );
    for message in &conversation.messages {
        assert_ne!(message.id, message.document.id);
    }
    state.publication().validate().unwrap();
}

#[test]
fn leaving_history_during_search_keeps_late_results_off_the_conversation_route() {
    let mut state = _history_conv();
    state.history_mut().loaded = true;
    state
        .view_event(nanika_protocol::ViewEvent::SearchChanged {
            text: "pending".into(),
            minimum_items: 30.try_into().unwrap()
        })
        .unwrap();
    state.close_child("history");
    assert!(state.history().loading);
    assert!(matches!(state.publication(), View::Conversation { .. }));
    state.receive(SessionEvent::History(Ok(Box::new(
        nanika_extension_chat::ProviderHistoryPage::new(Vec::new())
    ))));
    assert!(!state.history().loading);
    assert!(matches!(state.publication(), View::Conversation { .. }));
    state._history_open = true;
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert!(list.empty_loading.is_none());
}

#[test]
fn continuous_transcript_retains_native_order_and_documents_beyond_old_window_limit() {
    let mut state = _native_conv("native");
    for index in 0..800 {
        _send_tool(
            &mut state,
            "native",
            &format!("tool-{index}"),
            &format!("Read file {index}"),
            ProviderToolStatus::Completed
        );
    }
    let View::Conversation {
        conversation: before
    } = state.publication()
    else {
        panic!()
    };
    let before = _with_messages(&state, before);
    assert_eq!(before.messages.len(), 800);
    let documents: Vec<_> = before.messages.iter().map(|m| m.document.clone()).collect();
    _send_tool(
        &mut state,
        "native",
        "tool-800",
        "Last",
        ProviderToolStatus::Completed
    );
    let View::Conversation {
        conversation: after
    } = state.publication()
    else {
        panic!()
    };
    let after = _with_messages(&state, after);
    assert_eq!(after.messages.len(), 801);
    assert_eq!(before.transcript.id, after.transcript.id);
    assert_eq!(
        documents,
        after.messages[..800]
            .iter()
            .map(|m| m.document.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(after.messages.first().unwrap().id, "tool-0");
    assert_eq!(after.messages.last().unwrap().id, "tool-800");
    after.validate().unwrap();
}

#[test]
fn deleting_history_query_to_empty_keeps_loading_until_current_results_arrive() {
    for had_results in [false, true] {
        let mut state = _history_conv();
        state.history_mut().loaded = true;
        state.history_mut().query = "project".into();
        state.history_mut().requested_query = "project".into();
        if had_results {
            state.history_mut().entries.push(
                serde_json::from_value(serde_json::json!({
                    "sessionId": "existing", "cwd": "/tmp", "title": "project"
                }))
                .unwrap()
            );
        }
        for query in ["projec", "proje", "proj", "pro", "pr", "p", ""] {
            state
                .view_event(nanika_protocol::ViewEvent::SearchChanged {
                    text: query.into(),
                    minimum_items: 30.try_into().unwrap()
                })
                .unwrap();
            let View::List { list } = state.publication() else {
                panic!()
            };
            assert!(
                list.empty_loading.is_some(),
                "loading disappeared for {query:?}"
            );
            assert_eq!(list.total(), usize::from(had_results));
        }
        assert!(
            matches!(state.commands.pop_front(), Some(SessionCommand::History {query, ..}) if query == "projec")
        );
        // A superseded reply starts the coalesced empty query without an idle publication.
        state.receive(SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({"sessions": []})).unwrap()
        ))));
        let View::List { list } = state.publication() else {
            panic!()
        };
        assert!(list.empty_loading.is_some());
        assert_eq!(list.total(), usize::from(had_results));
        assert!(
            matches!(state.commands.pop_front(), Some(SessionCommand::History {query, ..}) if query.is_empty())
        );
        state.receive(SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({"sessions": [
                {"sessionId": "all-history", "cwd": "/tmp", "title": "Another conversation"}
            ]}))
            .unwrap()
        ))));
        let View::List { list } = state.publication() else {
            panic!()
        };
        assert!(list.empty_loading.is_none());
        assert_eq!(list.total(), 1);
        assert!(state.commands.is_empty());
    }
}

#[test]
fn clearing_search_restores_unfiltered_inventory_before_pending_search_finishes() {
    for empty in [false, true] {
        let mut state = _history_conv();
        let rows = if empty {
            serde_json::json!([])
        } else {
            serde_json::json!([
                {"sessionId": "cached", "cwd": "/tmp", "title": "Cached conversation"}
            ])
        };
        state.receive(SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({"sessions": rows})).unwrap()
        ))));
        state
            .view_event(nanika_protocol::ViewEvent::SearchChanged {
                text: "missing".into(),
                minimum_items: 30.try_into().unwrap()
            })
            .unwrap();
        state.commands.clear();
        state.receive(SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({"sessions": []})).unwrap()
        ))));
        for query in ["missin", ""] {
            state
                .view_event(nanika_protocol::ViewEvent::SearchChanged {
                    text: query.into(),
                    minimum_items: 30.try_into().unwrap()
                })
                .unwrap();
        }
        let View::List { list } = state.publication() else {
            panic!()
        };
        assert_eq!(list.total(), usize::from(!empty));
        assert!(list.empty_loading.is_none());
        assert!(state.history().loading);
        // The old search response must not overwrite the immediately restored inventory.
        state.receive(SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({"sessions": []})).unwrap()
        ))));
        let View::List { list } = state.publication() else {
            panic!()
        };
        assert_eq!(list.total(), usize::from(!empty));
        assert!(list.empty_loading.is_none());
        assert!(state.history().unfiltered.is_some());
    }
}

#[test]
fn loading_more_history_shows_progress_without_removing_existing_rows() {
    let mut state = _history_conv();
    state.receive(SessionEvent::History(Ok(Box::new(
        serde_json::from_value(serde_json::json!({"sessions": [
            {"sessionId": "first", "cwd": "/tmp", "title": "First conversation"}
        ], "nextCursor": "page-two"}))
        .unwrap()
    ))));
    let View::List { list } = state.publication() else {
        panic!()
    };
    state
        .view_event(nanika_protocol::ViewEvent::ListRangeChanged {
            collection_id: list.collection_id,
            offset: 0,
            count: 1.try_into().unwrap()
        })
        .unwrap();
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 1);
    assert!(list.empty_loading.is_some());
    assert!(list.sections[0].items[0].actions[0].enabled);
    state.receive(SessionEvent::History(Ok(Box::new(
        serde_json::from_value(serde_json::json!({"sessions": [
            {"sessionId": "second", "cwd": "/tmp", "title": "Second conversation"}
        ]}))
        .unwrap()
    ))));
    let View::List { list } = state.publication() else {
        panic!()
    };
    assert_eq!(list.total(), 2);
    assert!(list.empty_loading.is_none());
    assert_eq!(state.history().unfiltered.as_ref().unwrap().len(), 2);
}

#[test]
fn native_item_snapshots_replace_streams_and_attachment_reads_stay_scoped() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    let mut message = nanika_extension_chat::ProviderMessage::new(
        "reply".into(),
        nanika_protocol::ConversationMessageRole::Assistant,
        "Hello".into()
    );
    state.receive(SessionEvent::Message {
        session: "native".into(),
        message: message.clone(),
        append: true
    });
    message.text = "Hello world".into();
    message.timestamp = Some(1_700_000_000);
    message
        .attachments
        .push(nanika_extension_chat::MessageAttachment {
            label: "image".into(),
            source: "https://example.com/image.png".into()
        });
    state.receive(SessionEvent::Message {
        session: "native".into(),
        message: message.clone(),
        append: false
    });
    assert_eq!(state.transcript().messages().len(), 1);
    assert_eq!(state.transcript().messages()[0].text, "Hello world");
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    conversation.validate().unwrap();
    let attachment = &conversation.messages[0]
        .details
        .as_ref()
        .unwrap()
        .attachments[0];
    let read = TextRead {
        document_id: attachment.source.id.clone(),
        revision: attachment.source.revision.clone(),
        index: 0
    };
    assert!(state.read(&read).is_some());
    assert_eq!(
        state.read(&read).unwrap().value,
        "https://example.com/image.png"
    );
    let before = state.transcript().messages()[0].text.read_all().unwrap();
    message.text = "Foreign".into();
    state.receive(SessionEvent::Message {
        session: "other".into(),
        message,
        append: false
    });
    assert_eq!(state.transcript().messages()[0].text, before);
    let mut stale = read;
    stale.revision = "obsolete".into();
    assert!(state.read(&stale).is_none());
}

#[test]
fn identical_native_prompts_bind_pending_messages_in_submission_order() {
    let mut state = _conv();
    state.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    for submission in 1..=2 {
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: "Same prompt".into()
            })
            .unwrap();
    }
    for id in ["first", "second"] {
        state.receive(SessionEvent::Message {
            session: "native".into(),
            message: nanika_extension_chat::ProviderMessage::new(
                id.into(),
                nanika_protocol::ConversationMessageRole::User,
                "Same prompt".into()
            ),
            append: false
        });
    }
    assert_eq!(state.transcript().messages().len(), 2);
    assert_eq!(
        state.transcript().messages()[0].source_id.as_deref(),
        Some("first")
    );
    assert_eq!(
        state.transcript().messages()[1].source_id.as_deref(),
        Some("second")
    );
}

#[test]
fn details_expose_the_native_provider_and_conversation_identity() {
    let state = _native_conv("native-thread-123");
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let conversation = _with_messages(&state, conversation);
    conversation.validate().unwrap();
    assert!(conversation.metadata.iter().any(|entry| entry.title
        == nanika_protocol::message("context-conversation-id", [])
        && entry.value == "native-thread-123".into()
        && entry.copyable == Some(true)));
    assert!(conversation.metadata.iter().any(|entry| entry.title
        == nanika_protocol::message("context-provider", [])
        && entry.value == "Codex".into()));
}

#[test]
fn structured_input_reaches_the_provider_without_flattening_attachments() {
    use nanika_protocol::ConversationPromptPart;
    let mut state = _conv();
    let parts = vec![
        ConversationPromptPart::Text {
            text: "Inspect ".into()
        },
        ConversationPromptPart::File {
            id: "file-1".into(),
            name: "image.png".into(),
            path: std::env::temp_dir()
                .join("image.png")
                .to_string_lossy()
                .into_owned(),
            size: 42,
            image: true
        },
        ConversationPromptPart::Text {
            text: " please".into()
        },
    ];
    state
        .event(ConversationEvent::PromptSubmitted {
            binding: state.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            parts: parts.clone()
        })
        .unwrap();
    let Some(SessionCommand::Prompt { text, .. }) = state.commands.pop_front() else {
        panic!("prompt not routed");
    };
    assert_eq!(text.parts, parts);
}

struct TranscriptPublication {
    view: Box<nanika_protocol::ConversationView>,
    messages: Vec<nanika_protocol::ConversationMessage>
}
impl std::ops::Deref for TranscriptPublication {
    type Target = nanika_protocol::ConversationView;
    fn deref(&self) -> &Self::Target {
        &self.view
    }
}
fn _with_messages(
    state: &ChatConversation,
    view: Box<nanika_protocol::ConversationView>
) -> TranscriptPublication {
    let mut messages = Vec::new();
    let mut offset = 0;
    loop {
        let request =
            nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Index {
                source: view.transcript.clone(),
                offset,
                since: 0
            });
        let chunk = state.read_source(&request).unwrap();
        chunk.validate_for(&request).unwrap();
        let nanika_protocol::SourceChunk::Transcript { entries, next, .. } = chunk else {
            panic!()
        };
        messages.extend(entries.into_iter().map(|entry| entry.message));
        match next {
            Some(next) => offset = next,
            None => break
        }
    }
    TranscriptPublication { view, messages }
}

#[test]
fn transcript_delta_indexes_only_latest_changes_and_keeps_native_order() {
    let mut state = _native_conv("native");
    for index in 0..200 {
        _send_tool(
            &mut state,
            "native",
            &format!("tool-{index}"),
            "Read",
            ProviderToolStatus::Completed
        );
    }
    let checkpoint = state.transcript_source().revision;
    for index in [199, 2, 199] {
        _send_tool(
            &mut state,
            "native",
            &format!("tool-{index}"),
            "Updated",
            ProviderToolStatus::Completed
        );
    }
    let request = nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Index {
        source: state.transcript_source(),
        offset: 0,
        since: checkpoint
    });
    let chunk = state.read_source(&request).unwrap();
    chunk.validate_for(&request).unwrap();
    let nanika_protocol::SourceChunk::Transcript { entries, next, .. } = chunk else {
        panic!()
    };
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.ordinal)
            .collect::<Vec<_>>(),
        [2, 199]
    );
    assert_eq!(next, None);
}

#[test]
fn restore_failure_clears_loading_state_and_allows_reconnect_completion() {
    let mut state = _conv();
    state.receive(SessionEvent::Loading {
        session: "thread-1".into()
    });
    state.receive(SessionEvent::Message {
        session: "thread-1".into(),
        message: nanika_extension_chat::ProviderMessage::new(
            "replay-1".into(),
            nanika_protocol::ConversationMessageRole::Assistant,
            "buffered".into()
        ),
        append: false
    });
    state.receive(SessionEvent::Failed {
        operation: "restore",
        error: "restore failed".into()
    });
    assert!(!state._transcript.is_loading());
    assert!(!state.is_connecting());
}

#[test]
fn loaded_same_session_preserves_unconfirmed_local_messages_and_active_operation() {
    let mut state = _conv();
    state.receive(SessionEvent::Draft {
        directory: std::env::temp_dir(),
        reset: true
    });
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    state
        .event(ConversationEvent::PromptSubmitted {
            binding: conversation.binding,
            submission_id: 1.try_into().unwrap(),
            control_id: "composer".into(),
            parts: vec![
                nanika_protocol::ConversationPromptPart::Text {
                    text: "Check attachment".into()
                },
                nanika_protocol::ConversationPromptPart::File {
                    id: "file-0".into(),
                    name: "notes.txt".into(),
                    path: "/tmp/notes.txt".into(),
                    size: 12,
                    image: false
                },
            ]
        })
        .unwrap();
    state.receive(SessionEvent::Loading {
        session: "thread-1".into()
    });
    state.receive(SessionEvent::Message {
        session: "thread-1".into(),
        message: nanika_extension_chat::ProviderMessage::new(
            "hist-1".into(),
            nanika_protocol::ConversationMessageRole::Assistant,
            "Prior reply".into()
        ),
        append: false
    });
    state.receive(SessionEvent::Loaded {
        session: "thread-1".into(),
        directory: std::env::temp_dir(),
        metadata: Vec::new(),
        result: Ok(Default::default())
    });
    assert_eq!(state.transcript().messages().len(), 2);
    assert_eq!(
        state.transcript().messages()[1].role,
        nanika_protocol::ConversationMessageRole::User
    );
    assert!(matches!(
        state.publication(),
        View::Conversation { conversation }
            if !matches!(
                conversation.operation.as_ref().map(|op| &op.state),
                Some(ConversationOperationState::Completed {})
            )
    ));
    // Reconcile optimistic user bubble with expanded attachment text in place.
    state.receive(SessionEvent::Message {
        session: "thread-1".into(),
        message: nanika_extension_chat::ProviderMessage::new(
            "user-msg-1".into(),
            nanika_protocol::ConversationMessageRole::User,
            "Check attachment\n/tmp/notes.txt".into()
        ),
        append: false
    });
    assert_eq!(state.transcript().messages().len(), 2);
    assert_eq!(
        state.transcript().messages()[1].source_id.as_deref(),
        Some("user-msg-1")
    );
}

#[test]
fn minimal_capabilities_omit_rename_history_modes_and_model_selects() {
    let mut state = ChatConversation::new(Provider::Claude, 7, ProviderCapabilities::minimal());
    assert_eq!(state.title(), Provider::Claude.name());
    assert!(state.binding().starts_with("claude-conversation-7-"));
    let option = serde_json::from_value(serde_json::json!({
        "id": "model", "name": "Model", "category": "model", "type": "select",
        "currentValue": "a", "options": [{ "value": "a", "name": "A" }]
    }))
    .unwrap();
    state.receive(SessionEvent::Created(
        Box::new(
            ProviderSessionSnapshot::new("native")
                .model_config(option)
                .modes(nanika_extension_chat::ProviderModes::new(
                    "default",
                    vec![nanika_extension_chat::ProviderMode::new(
                        "default", "Default"
                    )]
                ))
        ),
        std::env::temp_dir(),
        Vec::new()
    ));
    let View::Conversation { conversation } = state.publication() else {
        panic!("expected conversation view");
    };
    let action_ids: Vec<_> = conversation
        .actions
        .iter()
        .map(|action| action.id.as_str())
        .collect();
    assert!(!action_ids.contains(&"rename"));
    assert!(!action_ids.contains(&"history"));
    assert!(conversation.selects.is_empty());

    assert!(
        state
            .event(ConversationEvent::ActionInvoked {
                binding: state.binding().to_owned(),
                submission_id: 1.try_into().unwrap(),
                action_id: "history".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .is_err()
    );
    assert!(
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: 2.try_into().unwrap(),
                text: "/rename Should reject".into()
            })
            .is_err()
    );
    assert!(
        state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: 3.try_into().unwrap(),
                text: "/permissions".into()
            })
            .is_err()
    );
    assert!(state.child_view().is_none());
}

#[test]
fn composer_capability_disabled_commands_fail_in_conversation_without_dropping_view_event() {
    let mut state = ChatConversation::new(Provider::Codex, 8, ProviderCapabilities::minimal());
    for (index, command) in ["/permissions", "/resume", "/rename Title"]
        .into_iter()
        .enumerate()
    {
        let submission = u32::try_from(index + 1).unwrap().try_into().unwrap();
        let action = state
            .event(ConversationEvent::TextSubmitted {
                binding: state.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission,
                text: command.into()
            })
            .expect("capability-disabled composer command should surface inside conversation");
        assert!(matches!(
            action,
            crate::conversation_action::ConversationAction::None
        ));
        assert_eq!(state.transcript().len(), 1);
        assert_eq!(
            state.operation().map(|operation| operation.submission_id),
            Some(submission)
        );
        assert!(matches!(
            state.operation().map(|operation| &operation.state),
            Some(nanika_protocol::ConversationOperationState::Failed { .. })
        ));
    }
    assert!(state.child_view().is_none());
}

#[test]
fn submission_tracker_truncates_oversized_literal_failures_to_512_chars() {
    let mut tracker = crate::submission_tracker::SubmissionTracker::new(Provider::Codex, 1);
    let submission = 1.try_into().unwrap();
    tracker.admit(submission).unwrap();
    let oversized = "x".repeat(700);
    tracker.fail_operation(oversized);
    let Some(operation) = tracker.operation() else {
        panic!("expected operation");
    };
    let nanika_protocol::ConversationOperationState::Failed {
        message: nanika_protocol::LocalizedText::Literal(text)
    } = &operation.state
    else {
        panic!("expected literal failure message");
    };
    assert_eq!(text.chars().count(), 512);
}
