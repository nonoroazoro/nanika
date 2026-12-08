use nanika_protocol::{
    ConversationOperation, ConversationOperationState, ConversationView,
    MAX_CONVERSATION_PERMISSIONS
};

#[path = "fixtures/conversation.rs"]
mod conversation;
use conversation::view as _view;

#[test]
fn publication_carries_a_source_checkpoint_without_a_message_window() {
    let mut view = _view();
    view.transcript.count = u32::MAX as usize;
    view.validate().unwrap();
    view.transcript.count = 0;
    view.validate().unwrap();
    view.transcript.revision = 0;
    assert!(view.validate().is_err());
}

#[test]
fn setup_primary_action_cannot_alias_a_text_input_action() {
    let mut view = _view();
    view.setup = Some(nanika_protocol::ViewSetup {
        title: "Configure".into(),
        description: "Choose a folder to continue.".into(),
        primary_action_id: "stop".into(),
        secondary_action_ids: Vec::new()
    });
    view.validate().unwrap();
    for action in ["send", "rename"] {
        view.setup.as_mut().unwrap().primary_action_id = action.into();
        assert!(
            view.validate()
                .unwrap_err()
                .contains("setup cannot use a text input action")
        );
    }
    view.setup.as_mut().unwrap().primary_action_id = "stop".into();
    view.validate().unwrap();
    nanika_protocol::ConversationEvent::ActionInvoked {
        binding: view.binding.clone(),
        submission_id: 1.try_into().unwrap(),
        action_id: "stop".into(),
        invocation: nanika_protocol::ActionInvocation::Explicit
    }
    .validate_for(&view)
    .unwrap();
}

#[test]
fn setup_controls_preserve_retained_messages_and_require_an_enabled_action() {
    let mut view = _view();
    view.transcript.count = 0;
    view.setup = Some(nanika_protocol::ViewSetup {
        title: "Choose where to work".into(),
        description: "Use a temporary folder or choose a project.".into(),
        primary_action_id: "default-folder".into(),
        secondary_action_ids: Vec::new()
    });
    assert!(view.validate().is_err());
    view.actions.push(nanika_protocol::Action::primary(
        "default-folder",
        "Use default folder"
    ));
    view.validate().unwrap();
    let publication = nanika_protocol::View::Conversation {
        conversation: Box::new(view.clone())
    };
    assert!(publication.configuration_control().is_none());
    view.actions.last_mut().unwrap().enabled = false;
    assert!(view.validate().is_err());
    view.actions.last_mut().unwrap().enabled = true;
    view.transcript.count = 1;
    view.validate().unwrap();
    let publication = nanika_protocol::View::Conversation {
        conversation: Box::new(view)
    };
    assert!(publication.configuration_control().is_none());
}

#[test]
fn text_controls_require_a_declared_action_without_secondary_confirmation() {
    let mut view = _view();
    view.actions[0].confirmation_title = Some("Submit?".into());
    view.actions[0].allow_default_execution = false;
    assert!(view.validate().is_err());
    view.actions.remove(0);
    assert!(view.validate().is_err());
}

#[test]
fn pending_permissions_and_options_are_bounded_and_unambiguous() {
    let mut view = _view();
    let permission = view.permissions[0].clone();
    view.permissions.push(permission.clone());
    assert!(view.validate().is_err());
    view.permissions = (0..=MAX_CONVERSATION_PERMISSIONS)
        .map(|index| {
            let mut permission = permission.clone();
            permission.id = format!("request-{index}");
            permission
        })
        .collect();
    assert!(view.validate().is_err());
    view.permissions.pop();
    view.validate().unwrap();
    view.permissions[0]
        .options
        .push(permission.options[0].clone());
    assert!(view.validate().is_err());
    view.permissions[0].options.clear();
    assert!(view.validate().is_err());
}

#[test]
fn publication_roundtrips_without_transcripts_or_composer_drafts() {
    let view = _view();
    let json = serde_json::to_value(&view).unwrap();
    assert!(json.get("messages").is_none());
    assert!(json["composer"].get("value").is_none());
    assert_eq!(
        serde_json::from_value::<ConversationView>(json).unwrap(),
        view
    );
}

#[test]
fn compact_summary_is_optional_bounded_and_independently_localized() {
    let mut view = _view();
    assert!(
        serde_json::to_value(&view)
            .unwrap()
            .get("summary")
            .is_none()
    );
    let entry = nanika_protocol::ViewMetadata {
        copyable: None,
        title: nanika_protocol::message("context-directory", []),
        value: nanika_protocol::message("context-unknown", []).into()
    };
    view.summary = Some(vec![entry.clone(); 3]);
    view.validate().unwrap();
    let mut summary_fields = 0;
    view.visit_texts(&mut |name, _, _, _| {
        if name.starts_with("conversation summary") {
            summary_fields += 1;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(summary_fields, 6);
    view.summary.as_mut().unwrap().push(entry);
    assert!(view.validate().is_err());
    view.summary.as_mut().unwrap().pop();
    view.summary.as_mut().unwrap()[0].value = "x".repeat(513).into();
    assert!(view.validate().is_err());
    view.summary.as_mut().unwrap()[0].value =
        nanika_protocol::ViewMetadataValue::Bytes { bytes: u64::MAX };
    assert!(view.validate().is_err());
}

#[test]
fn presentation_limits_include_hidden_controls_and_failure_messages() {
    let mut view = _view();
    view.permissions[0].description = "x".repeat(2_049).into();
    assert!(view.validate().is_err());
    view = _view();
    view.rename.as_mut().unwrap().placeholder = "x".repeat(257).into();
    assert!(view.validate().is_err());
    view = _view();
    view.operation = Some(ConversationOperation {
        submission_id: 1.try_into().unwrap(),
        state: ConversationOperationState::Failed {
            message: " ".into()
        }
    });
    assert!(view.validate().is_err());
}

#[test]
fn selects_replace_only_unique_existing_summary_positions() {
    let mut view = _view();
    view.summary = Some(vec![nanika_protocol::ViewMetadata {
        copyable: None,
        title: "Model".into(),
        value: "A".into()
    }]);
    view.selects.push(nanika_protocol::ConversationSelect {
        id: "model".into(),
        title: "Model".into(),
        selected_value: "a".into(),
        options: vec![nanika_protocol::ViewFilterOption {
            group: None,
            value: "a".into(),
            title: "A".into()
        }],
        enabled: true,
        summary_index: Some(0)
    });
    view.validate().unwrap();
    view.selects[0].summary_index = Some(1);
    assert!(view.validate().is_err());
    view.selects[0].summary_index = Some(0);
    let mut duplicate = view.selects[0].clone();
    duplicate.id = "other".into();
    view.selects.push(duplicate);
    assert!(view.validate().is_err());
    view.selects[1].summary_index = None;
    view.validate().unwrap();
}

#[test]
fn permission_details_remain_verbatim_and_bounded_independently_of_localized_copy() {
    let mut view = _view();
    let details = "中文".repeat(1024);
    view.permissions[0].description = nanika_protocol::message("permission-command", []);
    view.permissions[0].details = Some(details.clone());
    assert!(view.validate().is_ok());
    let encoded = serde_json::to_value(&view).unwrap();
    assert_eq!(encoded["permissions"][0]["details"], details);
    view.permissions[0].details.as_mut().unwrap().push('x');
    assert!(view.validate().is_err());
    view.permissions[0].details = Some("command\0hidden".into());
    assert!(view.validate().is_err());
}

#[test]
fn setup_secondary_actions_require_distinct_enabled_non_input_actions() {
    let mut view = _view();
    view.setup = Some(nanika_protocol::ViewSetup {
        title: "Start".into(),
        description: "Choose an entry path.".into(),
        primary_action_id: "stop".into(),
        secondary_action_ids: vec!["history".into()]
    });
    view.actions
        .push(nanika_protocol::Action::primary("history", "History"));
    view.validate().unwrap();
    for invalid in ["stop", "send", "rename", "missing"] {
        view.setup.as_mut().unwrap().secondary_action_ids = vec![invalid.into()];
        assert!(view.validate().is_err());
    }
}

#[test]
fn stop_role_is_unique_and_distinct_from_text_inputs() {
    let mut view = _view();
    view.actions[2].role = Some(nanika_protocol::ActionRole::Stop);
    view.validate().unwrap();

    let mut duplicate = nanika_protocol::Action::primary("stop-2", "Stop 2");
    duplicate.role = Some(nanika_protocol::ActionRole::Stop);
    view.actions.push(duplicate);
    assert!(
        view.validate()
            .unwrap_err()
            .contains("multiple stop actions")
    );

    view.actions.pop();
    view.actions[2].role = None;
    view.actions[0].role = Some(nanika_protocol::ActionRole::Stop);
    assert!(
        view.validate()
            .unwrap_err()
            .contains("stop action cannot share a text input action")
    );
}

#[test]
fn conversation_message_interrupted_roundtrips_and_omits_false_default() {
    let mut message = nanika_protocol::ConversationMessage {
        id: "msg-1".into(),
        role: nanika_protocol::ConversationMessageRole::Tool,
        severity: None,
        label: Some("tool-running".into()),
        interrupted: false,
        explanation: None,
        details: None,
        document: nanika_protocol::TextDocumentIndex::new("doc-1".into(), "1".into(), "cmd")
            .unwrap()
            .document
    };
    let false_json = serde_json::to_value(&message).unwrap();
    assert!(false_json.get("interrupted").is_none());
    assert_eq!(
        serde_json::from_value::<nanika_protocol::ConversationMessage>(false_json).unwrap(),
        message
    );

    message.interrupted = true;
    let true_json = serde_json::to_value(&message).unwrap();
    assert_eq!(true_json["interrupted"], true);
    assert_eq!(
        serde_json::from_value::<nanika_protocol::ConversationMessage>(true_json).unwrap(),
        message
    );
}
