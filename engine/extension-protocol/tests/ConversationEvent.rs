use nanika_protocol::{
    ActionInvocation, ConversationEvent, ConversationOperationState, MAX_COMPOSER_CHARS
};

#[path = "fixtures/conversation.rs"]
mod conversation;
use conversation::view as _view;

#[test]
fn transcript_revision_preserves_input_binding() {
    let mut view = _view();
    let input = _submit("composer", "Hello 世界\nContinue here.");
    input.validate_for(&view).unwrap();
    view.transcript.revision += 1;
    input.validate_for(&view).unwrap();
    view.binding = "another-native-session".into();
    assert!(input.validate_for(&view).is_err());
}

#[test]
fn input_limits_count_unicode_scalars_and_preserve_the_original_text() {
    let mut view = _view();
    view.composer.max_chars = 2;
    _submit("composer", "🌏你").validate_for(&view).unwrap();
    assert!(_submit("composer", "🌏你好").validate_for(&view).is_err());
    for text in ["", " \n\t", "hello\0world", "hello\u{1b}[31m"] {
        assert!(_submit("composer", text).validate_for(&view).is_err());
    }
    view.composer.max_chars = MAX_COMPOSER_CHARS + 1;
    assert!(view.validate().is_err());
    view.composer.max_chars = 0;
    assert!(view.validate().is_err());
}

#[test]
fn rename_is_a_distinct_single_line_control_with_a_smaller_limit() {
    let mut view = _view();
    _submit("rename", "Native title")
        .validate_for(&view)
        .unwrap();
    for text in [
        "line\nbreak",
        "line\rbreak",
        "tab\tseparated",
        &"x".repeat(257)
    ] {
        assert!(_submit("rename", text).validate_for(&view).is_err());
    }
    view.rename.as_mut().unwrap().id = "composer".into();
    assert!(view.validate().is_err());
    view.rename.as_mut().unwrap().id = "rename".into();
    view.rename.as_mut().unwrap().action_id = "send".into();
    assert!(view.validate().is_err());
}

#[test]
fn disabled_input_requires_an_explanation_and_never_admits_a_submission() {
    let mut view = _view();
    view.actions[0].enabled = false;
    assert!(view.validate().is_err());
    view.disabled_reason = Some("Waiting for the current operation.".into());
    view.validate().unwrap();
    assert!(
        _submit("composer", "retain this draft")
            .validate_for(&view)
            .is_err()
    );
    view.actions[0].enabled = true;
    _submit("composer", "retain this draft")
        .validate_for(&view)
        .unwrap();
}

#[test]
fn ordinary_actions_cannot_bypass_text_submission_or_confirmation() {
    let mut view = _view();
    let mut event = ConversationEvent::ActionInvoked {
        binding: "session-binding".into(),
        submission_id: 1.try_into().unwrap(),
        action_id: "send".into(),
        invocation: ActionInvocation::Explicit
    };
    assert!(event.validate_for(&view).is_err());
    if let ConversationEvent::ActionInvoked { action_id, .. } = &mut event {
        *action_id = "stop".into();
    }
    event.validate_for(&view).unwrap();
    view.actions[2].confirmation_title = Some("Stop this turn?".into());
    view.actions[2].allow_default_execution = false;
    assert!(event.validate_for(&view).is_err());
    if let ConversationEvent::ActionInvoked { invocation, .. } = &mut event {
        *invocation = ActionInvocation::Confirmed;
    }
    event.validate_for(&view).unwrap();
}

#[test]
fn permission_authority_is_exactly_the_current_pending_options_and_binding() {
    let mut view = _view();
    let event = ConversationEvent::PermissionSelected {
        binding: "session-binding".into(),
        request_id: "permission-1".into(),
        option_id: "allow-once".into()
    };
    event.validate_for(&view).unwrap();
    view.permissions[0].options.remove(0);
    assert!(event.validate_for(&view).is_err());
    view = _view();
    view.binding = "another-session".into();
    assert!(event.validate_for(&view).is_err());
    view = _view();
    view.permissions.clear();
    assert!(event.validate_for(&view).is_err());
}

#[test]
fn wire_rejects_authority_overrides_and_unexpected_operation_payloads() {
    let event = _submit("composer", "hello");
    for key in ["extensionId", "instanceId", "viewId", "path", "commands"] {
        let mut json = serde_json::to_value(&event).unwrap();
        json[key] = "forged".into();
        assert!(serde_json::from_value::<ConversationEvent>(json).is_err());
    }
    for state in ["pending", "admitted", "completed"] {
        assert!(
            serde_json::from_value::<ConversationOperationState>(serde_json::json!({
                "kind": state, "text": "must not be stored"
            }))
            .is_err()
        );
    }
    for invalid in [
        serde_json::json!(0),
        serde_json::json!(-1),
        serde_json::json!(4294967296_u64),
        serde_json::json!(1.5),
        serde_json::json!("1")
    ] {
        let mut json = serde_json::to_value(&event).unwrap();
        json["submission_id"] = invalid;
        assert!(serde_json::from_value::<ConversationEvent>(json).is_err());
    }
}

fn _submit(control_id: &str, text: &str) -> ConversationEvent {
    ConversationEvent::TextSubmitted {
        binding: "session-binding".into(),
        control_id: control_id.into(),
        submission_id: 1.try_into().unwrap(),
        text: text.into()
    }
}

#[test]
fn text_reply_requires_matching_settled_admission_and_same_conversation() {
    let event = _submit("composer", "hello");
    let mut conversation = _view();
    assert!(event.validate_response(None).is_err());
    for (id, state, valid) in [
        (1, ConversationOperationState::Pending {}, false),
        (2, ConversationOperationState::Admitted {}, false),
        (1, ConversationOperationState::Admitted {}, true),
        (1, ConversationOperationState::Completed {}, true),
        (
            1,
            ConversationOperationState::Failed {
                message: "Not admitted.".into()
            },
            true
        )
    ] {
        conversation.operation = Some(nanika_protocol::ConversationOperation {
            submission_id: id.try_into().unwrap(),
            state
        });
        let view = nanika_protocol::View::Conversation {
            conversation: Box::new(conversation.clone())
        };
        assert_eq!(event.validate_response(Some(&view)).is_ok(), valid);
    }
    conversation.binding = "other".into();
    assert!(
        event
            .validate_response(Some(&nanika_protocol::View::Conversation {
                conversation: Box::new(conversation.clone())
            }))
            .is_err()
    );
    conversation.operation = Some(nanika_protocol::ConversationOperation {
        submission_id: 1.try_into().unwrap(),
        state: ConversationOperationState::Replaced {
            previous_binding: "wrong-binding".into()
        }
    });
    assert!(
        event
            .validate_response(Some(&nanika_protocol::View::Conversation {
                conversation: Box::new(conversation.clone())
            }))
            .is_err()
    );
    conversation.operation = Some(nanika_protocol::ConversationOperation {
        submission_id: 1.try_into().unwrap(),
        state: ConversationOperationState::Replaced {
            previous_binding: "session-binding".into()
        }
    });
    conversation.validate().unwrap();
    event
        .validate_response(Some(&nanika_protocol::View::Conversation {
            conversation: Box::new(conversation.clone())
        }))
        .unwrap();
    // Replaced with the same binding is invalid, and option selection cannot rebind.
    let mut same_binding = conversation.clone();
    same_binding.binding = "session-binding".into();
    assert!(same_binding.validate().is_err());
    assert!(
        ConversationEvent::OptionSelected {
            binding: "session-binding".into(),
            control_id: "model".into(),
            submission_id: 1.try_into().unwrap(),
            value: "a".into()
        }
        .validate_response(Some(&nanika_protocol::View::Conversation {
            conversation: Box::new(conversation)
        }))
        .is_err()
    );
}

#[test]
fn permission_replies_must_settle_the_requested_work() {
    let mut conversation = _view();
    let permission = ConversationEvent::PermissionSelected {
        binding: conversation.binding.clone(),
        request_id: "permission-1".into(),
        option_id: "allow-once".into()
    };
    let wrap = |conversation| nanika_protocol::View::Conversation {
        conversation: Box::new(conversation)
    };
    assert!(
        permission
            .validate_response(Some(&wrap(conversation.clone())))
            .is_err()
    );
    conversation.permissions.clear();
    permission
        .validate_response(Some(&wrap(conversation.clone())))
        .unwrap();
}

#[test]
fn select_requires_current_enabled_options_and_an_acknowledged_bound_reply() {
    let mut view = _view();
    view.selects.push(nanika_protocol::ConversationSelect {
        id: "model".into(),
        summary_index: None,
        presentation: None,
        group: None,
        title: "Model".into(),
        selected_value: "a".into(),
        enabled: true,
        options: vec![
            nanika_protocol::ViewFilterOption {
                group: None,
                value: "a".into(),
                title: "A".into()
            },
            nanika_protocol::ViewFilterOption {
                group: None,
                value: "b".into(),
                title: "B".into()
            },
        ]
    });
    let event = ConversationEvent::OptionSelected {
        binding: view.binding.clone(),
        control_id: "model".into(),
        submission_id: 1.try_into().unwrap(),
        value: "b".into()
    };
    event.validate_for(&view).unwrap();
    assert!(
        event
            .validate_response(Some(&nanika_protocol::View::Conversation {
                conversation: Box::new(view.clone())
            }))
            .is_err()
    );
    view.operation = Some(nanika_protocol::ConversationOperation {
        submission_id: 1.try_into().unwrap(),
        state: ConversationOperationState::Admitted {}
    });
    event
        .validate_response(Some(&nanika_protocol::View::Conversation {
            conversation: Box::new(view.clone())
        }))
        .unwrap();
    view.selects[0].enabled = false;
    assert!(event.validate_for(&view).is_err());
    view.selects[0].enabled = true;
    view.selects[0].selected_value = "b".into();
    assert!(event.validate_for(&view).is_ok());
    view.selects[0].selected_value = "a".into();
    view.selects[0].options.pop();
    assert!(event.validate_for(&view).is_err());
    view.selects[0].id = view.composer.id.clone();
    assert!(view.validate().is_err());
}

#[test]
fn structured_prompts_bound_files_and_cannot_target_rename() {
    use nanika_protocol::ConversationPromptPart;
    let view = _view();
    let file = ConversationPromptPart::File {
        id: "file-1".into(),
        name: "example.png".into(),
        path: std::env::temp_dir()
            .join("example.png")
            .to_string_lossy()
            .into_owned(),
        size: 128,
        image: true
    };
    let event = |parts, control_id: &str| ConversationEvent::PromptSubmitted {
        binding: view.binding.clone(),
        control_id: control_id.into(),
        submission_id: 1.try_into().unwrap(),
        parts
    };
    event(vec![file.clone()], "composer")
        .validate_for(&view)
        .unwrap();
    assert!(
        event(vec![file.clone(), file.clone()], "composer")
            .validate_for(&view)
            .is_err()
    );
    assert!(
        event(vec![file.clone()], "rename")
            .validate_for(&view)
            .is_err()
    );
    assert!(event(Vec::new(), "composer").validate_for(&view).is_err());
    let mut relative = file;
    if let ConversationPromptPart::File { path, .. } = &mut relative {
        *path = "relative.png".into();
    }
    assert!(
        event(vec![relative], "composer")
            .validate_for(&view)
            .is_err()
    );
}
