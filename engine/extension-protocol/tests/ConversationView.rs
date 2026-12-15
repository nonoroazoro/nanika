use nanika_protocol::{
    ConversationOperation, ConversationOperationState, MAX_CONVERSATION_PERMISSIONS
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
        primary_action_id: "stop".into(),
        secondary_action_ids: Vec::new(),
        recent_loading: None,
        recent_section: None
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
        primary_action_id: "default-folder".into(),
        secondary_action_ids: Vec::new(),
        recent_loading: None,
        recent_section: None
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
        tone: None,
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
        tone: None,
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
        summary_index: Some(0),
        presentation: None,
        group: None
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
        primary_action_id: "stop".into(),
        secondary_action_ids: vec!["history".into()],
        recent_loading: None,
        recent_section: None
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
fn setup_recent_section_enforces_bounds_unique_enabled_actions_and_text_limits() {
    let mut view = _view();
    view.actions
        .push(nanika_protocol::Action::primary("recent-0", "Resume"));
    view.actions
        .push(nanika_protocol::Action::primary("recent-1", "Resume"));
    view.actions
        .push(nanika_protocol::Action::primary("recent-2", "Resume"));
    view.actions
        .push(nanika_protocol::Action::primary("recent-3", "Resume"));
    let item = |id: &str| nanika_protocol::ViewSetupItem {
        action_id: id.into(),
        title: "Previous thread".into()
    };
    view.setup = Some(nanika_protocol::ViewSetup {
        title: "Start".into(),
        primary_action_id: "stop".into(),
        secondary_action_ids: Vec::new(),
        recent_loading: None,
        recent_section: Some(nanika_protocol::ViewSetupSection {
            title: "Recent".into(),
            items: vec![item("recent-0"), item("recent-1")]
        })
    });
    view.validate().unwrap();

    let mut visited = Vec::new();
    view.visit_texts(&mut |field, text, max, _| {
        if field.starts_with("conversation setup recent") {
            visited.push((field.to_owned(), format!("{text:?}"), max));
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(visited.len(), 3);

    // Empty and >3 items are rejected.
    view.setup
        .as_mut()
        .unwrap()
        .recent_section
        .as_mut()
        .unwrap()
        .items = Vec::new();
    assert!(view.validate().is_err());
    view.setup
        .as_mut()
        .unwrap()
        .recent_section
        .as_mut()
        .unwrap()
        .items = vec![
        item("recent-0"),
        item("recent-1"),
        item("recent-2"),
        item("recent-3"),
    ];
    assert!(view.validate().is_err());

    // Disabled, duplicate, or text-input action IDs are rejected.
    view.setup
        .as_mut()
        .unwrap()
        .recent_section
        .as_mut()
        .unwrap()
        .items = vec![item("stop")];
    assert!(view.validate().is_err());
    view.setup
        .as_mut()
        .unwrap()
        .recent_section
        .as_mut()
        .unwrap()
        .items = vec![item("send")];
    assert!(view.validate().is_err());
    view.setup
        .as_mut()
        .unwrap()
        .recent_section
        .as_mut()
        .unwrap()
        .items = vec![item("recent-0")];
    view.actions
        .iter_mut()
        .find(|action| action.id == "recent-0")
        .unwrap()
        .enabled = false;
    assert!(view.validate().is_err());

    // Loading state is mutually exclusive with recent items and enforces text limits.
    view.setup.as_mut().unwrap().recent_loading = Some("Recent".into());
    assert!(view.validate().is_err());
    view.setup.as_mut().unwrap().recent_section = None;
    view.validate().unwrap();
    view.visit_texts(&mut |field, _text, _max, allow_empty| {
        if field == "conversation setup recent loading" && allow_empty {
            return Err("unexpected allow_empty".into());
        }
        Ok(())
    })
    .unwrap();
    view.setup.as_mut().unwrap().recent_loading = Some("".into());
    let empty_err = view.visit_texts(&mut |_, text, _, allow_empty| match text {
        nanika_protocol::LocalizedText::Literal(s) if !allow_empty && s.is_empty() => {
            Err("empty".into())
        }
        _ => Ok(())
    });
    assert!(empty_err.is_err());
    view.setup.as_mut().unwrap().recent_loading = Some("a".repeat(129).into());
    let long_err = view.visit_texts(&mut |_, text, max, _| match text {
        nanika_protocol::LocalizedText::Literal(s) if s.chars().count() > max => {
            Err("too long".into())
        }
        _ => Ok(())
    });
    assert!(long_err.is_err());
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
fn invalid_conversation_icon_is_rejected() {
    let mut view = _view();
    for path in ["", "../icon.svg", "/abs/icon.svg", "nested/../../icon.svg"] {
        view.icon = Some(nanika_protocol::ViewItemIcon::Package { path: path.into() });
        assert!(view.validate().is_err());
    }
    view.icon = Some(nanika_protocol::ViewItemIcon::Package {
        path: "assets/icon.png".into()
    });
    view.validate().unwrap();
}

#[test]
fn select_presentation_group_toggle_and_bounds_are_validated() {
    let option = |value: &str| nanika_protocol::ViewFilterOption {
        value: value.into(),
        title: value.into(),
        group: None
    };
    let mut view = _view();
    for index in 0..8 {
        view.selects.push(nanika_protocol::ConversationSelect {
            id: format!("control-{index}"),
            title: format!("Control {index}").into(),
            selected_value: "a".into(),
            options: vec![option("a"), option("b")],
            summary_index: None,
            presentation: Some(nanika_protocol::ConversationSelectPresentation::Scale),
            group: Some("model".into()),
            enabled: true
        });
    }
    view.validate().unwrap();

    let mut ninth = view.selects[0].clone();
    ninth.id = "control-8".into();
    view.selects.push(ninth);
    assert!(view.validate().is_err());

    view.selects.truncate(1);
    view.selects[0].group = Some("bad group".into());
    assert!(view.validate().is_err());

    view.selects[0].group = Some("model".into());
    view.selects[0].presentation = Some(nanika_protocol::ConversationSelectPresentation::Toggle);
    view.validate().unwrap();
    view.selects[0].options.push(option("c"));
    assert!(view.validate().is_err());
}
