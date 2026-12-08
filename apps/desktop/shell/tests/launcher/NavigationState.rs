use nanika_protocol::{DetailContent, DetailView, View, ViewEvent};

use super::super::launcher_coordinator::apply_invocation_completion;
use super::super::{
    DesktopRuntime, MAX_NAVIGATION_DEPTH, NavigationState, ReadTextRequest, SearchSession,
    ViewEventRequest, ViewOperation, authorize_view_event, view_invalidation_delivery
};
use crate::conversation_fixture;

#[test]
fn layout_follows_live_navigation_ownership_and_restores_the_root_preset() {
    use nanika_host::PreferredWindowSize::{Compact, Expanded};
    let mut navigation = _input_navigation();
    let mut extension = _extension("test.extension");
    extension.preferred_window_size = Expanded;
    assert_eq!(
        navigation.preferred_window_size(&[extension.clone()]),
        Expanded
    );
    navigation
        .apply(
            &extension,
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "child".into(),
                revision: 1,
                view: Box::new(text_view("child"))
            }
        )
        .unwrap();
    assert_eq!(
        navigation.preferred_window_size(&[extension.clone()]),
        Expanded
    );
    navigation
        .apply(&extension, 1, 1, nanika_protocol::NavigationEffect::Pop)
        .unwrap();
    assert_eq!(
        navigation.preferred_window_size(&[extension.clone()]),
        Expanded
    );
    extension.enabled = false;
    assert_eq!(
        navigation.preferred_window_size(&[extension.clone()]),
        Compact
    );
    extension.enabled = true;
    extension.instance_id = Some(2);
    assert_eq!(
        navigation.preferred_window_size(&[extension.clone()]),
        Compact
    );
    extension.instance_id = Some(1);
    navigation
        .apply(&extension, 1, 1, nanika_protocol::NavigationEffect::Pop)
        .unwrap();
    assert_eq!(navigation.preferred_window_size(&[extension]), Compact);
}

#[test]
fn live_routes_include_covered_parents_without_granting_input_authority() {
    let mut navigation = _input_navigation();
    navigation.replace_view(
        1,
        2,
        View::Conversation {
            conversation: Box::new(conversation_fixture::view())
        }
    );
    assert_eq!(navigation.snapshot().route_ids, [1]);
    assert!(navigation.snapshot().conversation_input.is_some());
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "child".into(),
                revision: 1,
                view: Box::new(text_view("covered conversation"))
            }
        )
        .unwrap();
    assert_eq!(navigation.snapshot().route_ids, [1, 2]);
    assert!(navigation.snapshot().conversation_input.is_none());
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Pop
        )
        .unwrap();
    assert_eq!(navigation.snapshot().route_ids, [1]);
    assert!(navigation.snapshot().conversation_input.is_some());
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Pop
        )
        .unwrap();
    assert!(navigation.snapshot().route_ids.is_empty());
}

#[test]
fn conversation_admission_survives_streaming_but_not_session_switches() {
    let mut navigation = _input_navigation();
    let mut conversation = conversation_fixture::view();
    navigation.replace_view(
        1,
        2,
        View::Conversation {
            conversation: Box::new(conversation.clone())
        }
    );
    let request = _input_request(
        2,
        ViewEvent::Conversation {
            event: nanika_protocol::ConversationEvent::TextSubmitted {
                binding: conversation.binding.clone(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "Hello".into()
            }
        }
    );
    conversation.transcript.revision = 2;
    navigation.finish_refresh(
        1,
        Ok(Some((
            3,
            View::Conversation {
                conversation: Box::new(conversation.clone())
            }
        ))),
        None
    );
    navigation.authorize_input(&request, None).unwrap();
    navigation.admit_input(&request).unwrap();
    assert!(navigation.admit_input(&request).is_err());
    conversation.binding = "different-session".into();
    navigation.replace_view(
        1,
        4,
        View::Conversation {
            conversation: Box::new(conversation.clone())
        }
    );
    assert!(navigation.authorize_input(&request, None).is_err());
}

#[test]
fn conversation_reads_cover_each_published_message_and_revoke_late_revisions() {
    let mut navigation = _input_navigation();
    let mut conversation = conversation_fixture::view();
    conversation.transcript.count = 2;
    navigation.replace_view(
        1,
        2,
        View::Conversation {
            conversation: Box::new(conversation.clone())
        }
    );
    let read = ReadTextRequest {
        session_id: 1,
        route_id: 1,
        read: nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Text {
            source: conversation.transcript.clone(),
            read: nanika_protocol::TextRead {
                document_id: "second-text".into(),
                revision: "r1".into(),
                index: 0
            }
        })
    };
    navigation.authorize_text_read(&read).unwrap();
    navigation.revoke_text(
        "test.extension",
        1,
        &nanika_protocol::TextInvalidation {
            documents: Some(vec!["second-text".into()])
        }
    );
    assert!(navigation.authorize_text_read(&read).is_err());
    conversation.transcript.revision = 2;
    navigation.replace_view(
        1,
        3,
        View::Conversation {
            conversation: Box::new(conversation.clone())
        }
    );
    assert!(navigation.authorize_text_read(&read).is_ok());
    conversation.transcript.id = "replacement".into();
    navigation.replace_view(
        1,
        4,
        View::Conversation {
            conversation: Box::new(conversation)
        }
    );
    assert!(navigation.authorize_text_read(&read).is_err());
}

#[test]
fn modeless_navigation_updates_preserve_route_conversation_admission() {
    let mut navigation = _input_navigation();
    let conversation = conversation_fixture::view();
    navigation.replace_view(
        1,
        2,
        View::Conversation {
            conversation: Box::new(conversation)
        }
    );
    let request = _input_request(
        2,
        ViewEvent::Conversation {
            event: nanika_protocol::ConversationEvent::TextSubmitted {
                binding: "session-binding".into(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "Keep my draft".into()
            }
        }
    );
    navigation.clear_error();
    navigation.authorize_input(&request, None).unwrap();
    navigation.admit_input(&request).unwrap();
    navigation.complete_operation(Ok(()));
    assert_eq!(
        navigation
            .snapshot()
            .conversation_input
            .unwrap()
            .next_submission
            .unwrap()
            .get(),
        2
    );
    navigation.replace_view(1, 3, text_view("another view"));
    assert!(navigation.snapshot().conversation_input.is_none());
}

#[test]
fn disabled_or_unknown_actions_cannot_be_invoked() {
    let mut disabled = nanika_protocol::Action::primary("disabled", "Disabled");
    disabled.enabled = false;
    let view = View::Detail {
        detail: DetailView {
            title: None,
            content: DetailContent::Text {
                value: "content".to_owned(),
                document: nanika_protocol::TextDocumentIndex::new(
                    "test.text".into(),
                    "revision".into(),
                    "content"
                )
                .unwrap()
                .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: vec![disabled, nanika_protocol::Action::primary("open", "Open")]
        }
    };
    for id in ["disabled", "unknown"] {
        assert!(
            authorize_view_event(
                &view,
                &ViewEvent::ActionInvoked {
                    invocation: nanika_protocol::ActionInvocation::Default,
                    item_id: None,
                    action_id: id.to_owned()
                }
            )
            .is_err()
        );
    }
    assert!(
        authorize_view_event(
            &view,
            &ViewEvent::ActionInvoked {
                invocation: nanika_protocol::ActionInvocation::Default,
                item_id: None,
                action_id: "open".to_owned()
            }
        )
        .is_ok()
    );
    assert!(
        authorize_view_event(
            &view,
            &ViewEvent::ActionInvoked {
                invocation: nanika_protocol::ActionInvocation::Default,
                item_id: Some("another-item".to_owned()),
                action_id: "open".to_owned()
            }
        )
        .is_err()
    );
}

#[test]
fn resumed_events_are_authorized_for_every_host_rendered_view() {
    let view = View::Detail {
        detail: DetailView {
            title: None,
            content: DetailContent::Text {
                value: "content".to_owned(),
                document: nanika_protocol::TextDocumentIndex::new(
                    "test.text".into(),
                    "revision".into(),
                    "content"
                )
                .unwrap()
                .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: Vec::new()
        }
    };

    authorize_view_event(&view, &ViewEvent::Resumed)
        .expect("an active extension view should receive resume lifecycle events");
}

fn text_view(value: &str) -> View {
    View::Detail {
        detail: DetailView {
            title: None,
            content: DetailContent::Text {
                value: value.to_owned(),
                document: nanika_protocol::TextDocumentIndex::new(
                    "test.text".into(),
                    "revision".into(),
                    value
                )
                .unwrap()
                .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: Vec::new()
        }
    }
}

#[test]
fn completed_view_is_presented() {
    let mut navigation = NavigationState::default();
    let completion = nanika_host::RuntimeInvocationCompletion {
        instance_id: 1,
        outcome: nanika_host::ExtensionInvocationOutcome::Completed {
            effect: nanika_protocol::NavigationEffect::Push {
                view_id: "created-view".to_owned(),
                revision: 1,
                view: Box::new(text_view("created"))
            }
        }
    };
    apply_invocation_completion(completion, |effect| {
        navigation.apply(&_extension("test.extension"), 1, 1, effect)
    })
    .unwrap();
    assert_eq!(navigation.stack.last().unwrap().view_id, "created-view");
}

#[test]
fn completed_view_cleanup_failure_is_preserved() {
    let mut cleanup_attempted = false;
    let completion = nanika_host::RuntimeInvocationCompletion {
        instance_id: 1,
        outcome: nanika_host::ExtensionInvocationOutcome::Completed {
            effect: nanika_protocol::NavigationEffect::Push {
                view_id: "retired-view".to_owned(),
                revision: 1,
                view: Box::new(text_view("retired"))
            }
        }
    };
    let error = apply_invocation_completion(completion, |effect| {
        assert!(matches!(
            effect,
            nanika_protocol::NavigationEffect::Push { .. }
        ));
        cleanup_attempted = true;
        Err(nanika_host::OperationError::with_detail(
            nanika_host::OperationErrorCode::NavigationFailed,
            "closing retired view failed: extension disconnected"
        ))
    })
    .unwrap_err();
    assert!(cleanup_attempted);
    assert!(
        matches!(error, nanika_host::OperationError::Host { code: nanika_host::OperationErrorCode::NavigationFailed, detail: Some(detail) } if detail.contains("extension disconnected"))
    );
}

#[test]
fn navigation_rejects_overflow_without_discarding_existing_routes() {
    let mut navigation = NavigationState::default();
    for index in 0..MAX_NAVIGATION_DEPTH {
        navigation
            .apply(
                &_extension("test.extension"),
                1,
                1,
                nanika_protocol::NavigationEffect::Push {
                    view_id: format!("view-{index}"),
                    revision: 1,
                    view: Box::new(text_view("existing"))
                }
            )
            .unwrap();
    }
    let previous = navigation.stack.last().unwrap().route_id;
    assert!(
        navigation
            .apply(
                &_extension("test.extension"),
                1,
                1,
                nanika_protocol::NavigationEffect::Push {
                    view_id: "overflow".to_owned(),
                    revision: 1,
                    view: Box::new(text_view("new"))
                }
            )
            .unwrap_err()
            == nanika_host::OperationError::new(
                nanika_host::OperationErrorCode::NavigationDepthReached
            )
    );
    assert_eq!(navigation.stack.len(), MAX_NAVIGATION_DEPTH);
    assert_eq!(navigation.stack.last().unwrap().route_id, previous);
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Pop
        )
        .unwrap();
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "replacement".to_owned(),
                revision: 1,
                view: Box::new(text_view("new"))
            }
        )
        .unwrap();
}

#[test]
fn delayed_invalidation_cannot_cross_session_or_owner_boundaries() {
    let mut old = SearchSession::new(
        1,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    old.navigation
        .apply(
            &_extension("old.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "view".to_owned(),
                revision: 1,
                view: Box::new(text_view("old"))
            }
        )
        .unwrap();
    let route = old.navigation.stack[0].snapshot.clone();
    let mut new = SearchSession::new(
        2,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    new.navigation
        .apply(
            &_extension("new.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "view".to_owned(),
                revision: 1,
                view: Box::new(text_view("new"))
            }
        )
        .unwrap();
    let original = new.navigation.stack[0].view.clone();
    let old_guard = old.view_operation_lock.lock().unwrap();
    assert!(new.view_operation_lock.try_lock().is_ok());
    let mut state = DesktopRuntime {
        session: Some(new),
        ..Default::default()
    };
    view_invalidation_delivery::apply_completion(
        &mut state,
        1,
        &route,
        2,
        Some(text_view("stale")),
        None
    );
    view_invalidation_delivery::apply_completion(
        &mut state,
        2,
        &route,
        2,
        Some(text_view("wrong owner")),
        None
    );
    let current = &state.session.as_ref().unwrap().navigation.stack[0];
    assert!(std::sync::Arc::ptr_eq(&original, &current.view));
    assert_eq!(current.revision, 1);
    let current = current.snapshot.clone();
    view_invalidation_delivery::apply_completion(
        &mut state,
        2,
        &current,
        2,
        Some(text_view("fresh")),
        None
    );
    assert_eq!(
        state.session.as_ref().unwrap().navigation.stack[0].revision,
        2
    );
    drop(old_guard);
}

#[test]
fn queued_action_survives_selection_revision_without_changing_its_target() {
    let mut navigation = _input_navigation();
    let selection = _input_request(
        1,
        nanika_protocol::ViewEvent::SelectionChanged {
            collection_id: "test.collection".into(),
            index: 1
        }
    );
    navigation.authorize_input(&selection, None).unwrap();
    navigation.clear_error();
    let route = navigation.stack.last_mut().unwrap();
    route.snapshot.revision = 2;
    let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
        unreachable!()
    };
    list.selection = Some(nanika_protocol::ListSelection {
        index: 1,
        item: list.sections[0].items[1].clone()
    });
    navigation.complete_operation(Ok(()));

    // Enter/double-click was captured before selection's RPC or Channel update.
    let action = _input_request(
        1,
        ViewEvent::ActionInvoked {
            invocation: nanika_protocol::ActionInvocation::Default,
            item_id: Some("two".to_owned()),
            action_id: "copy".to_owned()
        }
    );
    assert_eq!(
        navigation.authorize_input(&action, None).unwrap().revision,
        2
    );
    // The same revision is still stale for an already-open menu.
    assert!(
        navigation.authorize_input(&action, Some(1)).unwrap_err()
            == nanika_host::OperationError::new(nanika_host::OperationErrorCode::ViewChanged)
    );
    assert_eq!(
        navigation
            .authorize_input(&action, Some(2))
            .unwrap()
            .revision,
        2
    );
}

#[test]
fn queued_actions_revalidate_removed_disabled_and_unknown_targets_after_invalidation() {
    for (item_id, action_id) in [("missing", "copy"), ("one", "missing"), ("two", "copy")] {
        let mut navigation = _input_navigation();
        let route = navigation.stack.last_mut().unwrap();
        route.snapshot.revision = 3;
        let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
            unreachable!()
        };
        list.sections[0].items[1].actions[0].enabled = false;
        let request = _input_request(
            1,
            ViewEvent::ActionInvoked {
                invocation: nanika_protocol::ActionInvocation::Default,
                item_id: Some(item_id.to_owned()),
                action_id: action_id.to_owned()
            }
        );
        assert!(navigation.authorize_input(&request, None).is_err());
    }
}

#[test]
fn queued_input_rejects_future_revisions_and_replaced_routes() {
    let mut navigation = _input_navigation();
    let mut request = _input_request(2, ViewEvent::Resumed);
    assert!(
        navigation.authorize_input(&request, None).unwrap_err()
            == nanika_host::OperationError::new(nanika_host::OperationErrorCode::ViewChanged)
    );
    request.revision = 1;
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Pop
        )
        .unwrap();
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "replacement".to_owned(),
                revision: 1,
                view: Box::new(text_view("new"))
            }
        )
        .unwrap();
    assert!(navigation.authorize_input(&request, None).is_err());
}

fn _input_navigation() -> NavigationState {
    let mut navigation = NavigationState::default();
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "clipboard".to_owned(),
                revision: 1,
                view: Box::new(View::List {
                    list: Box::new(nanika_protocol::ListView {
                        title: "Clipboard".into(),
                        search_placeholder: "Search".into(),
                        empty_title: "No items".into(),
                        empty_description: "Items will appear here when available.".into(),
                        has_more: false,
                        empty_loading: None,
                        empty_configuration: None,
                        search_text: String::new(),
                        layout: nanika_protocol::ListLayout::Plain,
                        sections: vec![nanika_protocol::ListSection {
                            id: "items".to_owned(),
                            title: None,
                            offset: 0,
                            total: 2,
                            items: ["one", "two"]
                                .into_iter()
                                .map(|id| nanika_protocol::ListItem {
                                    id: id.to_owned(),
                                    title: (id.to_owned()).into(),
                                    subtitle: None,
                                    icon: None,
                                    actions: vec![nanika_protocol::Action::primary("copy", "Copy")]
                                })
                                .collect()
                        }],
                        collection_id: "test.collection".into(),
                        selection: None,
                        detail: None,
                        filter: None
                    })
                })
            }
        )
        .unwrap();
    navigation
}

fn _input_request(revision: u64, event: ViewEvent) -> ViewEventRequest {
    ViewEventRequest {
        session_id: 1,
        route_id: 1,
        revision,
        operation: ViewOperation::Event { event }
    }
}

#[test]
fn action_policy_is_enforced_for_list_and_detail_and_confirmation_expires() {
    use nanika_protocol::{ActionInvocation, ActionStyle};
    let mut navigation = _input_navigation();
    let route = navigation.stack.last_mut().unwrap();
    let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
        unreachable!()
    };
    let action = &mut list.sections[0].items[0].actions[0];
    action.allow_default_execution = false;
    let mut detail = text_view("policy");
    let View::Detail { detail: content } = &mut detail else {
        unreachable!()
    };
    content.actions = vec![action.clone()];
    for (view, item_id) in [(&*route.view, Some("one".to_owned())), (&detail, None)] {
        let event = |invocation| ViewEvent::ActionInvoked {
            item_id: item_id.clone(),
            action_id: "copy".to_owned(),
            invocation
        };
        assert!(authorize_view_event(view, &event(ActionInvocation::Default)).is_err());
        assert!(authorize_view_event(view, &event(ActionInvocation::Explicit)).is_ok());
    }
    let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
        unreachable!()
    };
    let action = &mut list.sections[0].items[0].actions[0];
    action.style = ActionStyle::Destructive;
    action.confirmation_title = Some("Copy now?".into());
    let request = |invocation| {
        _input_request(
            1,
            ViewEvent::ActionInvoked {
                item_id: Some("one".to_owned()),
                action_id: "copy".to_owned(),
                invocation
            }
        )
    };
    assert!(
        navigation
            .authorize_input(&request(ActionInvocation::Explicit), None)
            .is_err()
    );
    assert!(
        navigation
            .authorize_input(&request(ActionInvocation::Confirmed), None)
            .is_ok()
    );
    navigation.stack.last_mut().unwrap().snapshot.revision = 2;
    assert!(
        navigation
            .authorize_input(&request(ActionInvocation::Confirmed), None)
            .unwrap_err()
            == nanika_host::OperationError::new(
                nanika_host::OperationErrorCode::ConfirmationChanged
            )
    );
}

#[test]
fn new_search_clears_action_errors() {
    let mut state = NavigationState::default();
    state.clear_error();
    state.complete_operation(Err(nanika_host::OperationError::with_detail(
        nanika_host::OperationErrorCode::InvocationFailed,
        "Permission denied"
    )));
    let revision = state.snapshot().revision;
    state.clear_error();
    assert!(state.snapshot().error.is_none());
    assert!(state.snapshot().revision > revision);
}

#[test]
fn content_reads_bind_to_collection_or_text_identity_not_selection_revision() {
    let mut navigation = _input_navigation();
    let route = navigation.stack.last_mut().unwrap();
    route.snapshot.revision = 2;
    let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
        unreachable!()
    };
    list.detail = Some(DetailView {
        title: None,
        content: DetailContent::Text {
            value: "second item".into(),
            document: nanika_protocol::TextDocumentIndex::new(
                "second".into(),
                "revision".into(),
                "second item"
            )
            .unwrap()
            .document,
            syntax_highlighting: false
        },
        metadata: vec![],
        actions: vec![]
    });
    for (event, valid) in [
        (
            ViewEvent::ListRangeChanged {
                collection_id: "test.collection".into(),
                offset: 1,
                count: std::num::NonZeroU32::new(30).unwrap()
            },
            true
        ),
        (
            ViewEvent::ListRangeChanged {
                collection_id: "obsolete".into(),
                offset: 0,
                count: std::num::NonZeroU32::new(30).unwrap()
            },
            false
        ),
        (
            ViewEvent::ListRangeChanged {
                collection_id: "test.collection".into(),
                offset: 2,
                count: std::num::NonZeroU32::new(30).unwrap()
            },
            false
        ),
        (
            ViewEvent::ListRangeChanged {
                collection_id: "test.collection".into(),
                offset: 0,
                count: std::num::NonZeroU32::new(501).unwrap()
            },
            false
        )
    ] {
        assert_eq!(
            navigation
                .authorize_input(&_input_request(1, event), None)
                .is_ok(),
            valid
        );
    }
}

#[test]
fn pasted_control_characters_have_the_same_search_contract_as_view_state() {
    let navigation = _input_navigation();
    let event = ViewEvent::SearchChanged {
        minimum_items: std::num::NonZeroU32::new(30).unwrap(),
        text: "\u{1b}[31m".into()
    };
    assert!(
        navigation
            .authorize_input(&_input_request(1, event), None)
            .is_ok()
    );
}

#[test]
fn selection_authority_outlives_delivery_windows_but_not_collection_identity() {
    let mut navigation = _input_navigation();
    let request = _input_request(
        1,
        ViewEvent::SelectionChanged {
            collection_id: "test.collection".into(),
            index: 0
        }
    );
    let route = navigation.stack.last_mut().unwrap();
    route.snapshot.revision = 2;
    let View::List { list } = std::sync::Arc::make_mut(&mut route.snapshot.view) else {
        unreachable!()
    };
    list.sections[0].offset = 1;
    list.sections[0].items.remove(0);
    navigation.authorize_input(&request, None).unwrap();
    assert!(
        navigation
            .authorize_input(
                &_input_request(
                    1,
                    ViewEvent::SelectionChanged {
                        collection_id: "test.collection".into(),
                        index: 2
                    }
                ),
                None
            )
            .is_err()
    );
    let View::List { list } =
        std::sync::Arc::make_mut(&mut navigation.stack.last_mut().unwrap().snapshot.view)
    else {
        unreachable!()
    };
    list.collection_id = "new.collection".into();
    assert!(navigation.authorize_input(&request, None).is_err());
}

#[test]
fn text_reads_follow_document_revision_and_current_route_without_navigation_pending() {
    let mut navigation = NavigationState::default();
    navigation
        .apply(
            &_extension("test.extension"),
            7,
            3,
            nanika_protocol::NavigationEffect::Push {
                view_id: "text-view".into(),
                revision: 1,
                view: Box::new(text_view("source"))
            }
        )
        .unwrap();
    let mut request = ReadTextRequest {
        session_id: 1,
        route_id: navigation.stack.last().unwrap().route_id,
        read: nanika_protocol::TextRead {
            document_id: "test.text".into(),
            revision: "revision".into(),
            index: 0
        }
        .into()
    };
    let before = navigation.revision;
    assert!(navigation.authorize_text_read(&request).is_ok());
    assert_eq!(navigation.revision, before);
    navigation.stack.last_mut().unwrap().snapshot.revision += 1;
    assert!(
        navigation.authorize_text_read(&request).is_ok(),
        "presentation revisions do not revoke immutable content"
    );
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.revision = "obsolete".into();
    }
    assert!(navigation.authorize_text_read(&request).is_err());
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.revision = "revision".into();
    }
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.index = 1;
    }
    assert!(navigation.authorize_text_read(&request).is_err());
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.index = 0;
    }
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.document_id = "foreign".into();
    }
    assert!(navigation.authorize_text_read(&request).is_err());
    if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
        read.document_id = "test.text".into();
    }
    request.route_id += 1;
    assert!(navigation.authorize_text_read(&request).is_err());
    navigation.stack.clear();
    assert!(navigation.authorize_text_read(&request).is_err());
}

#[test]
fn source_revocation_rejects_reads_before_refresh_and_preserves_presentation_authority() {
    for documents in [None, Some(vec!["test.text".into()])] {
        let mut navigation = NavigationState::default();
        navigation
            .apply(
                &_extension("test.extension"),
                7,
                3,
                nanika_protocol::NavigationEffect::Push {
                    view_id: "text-view".into(),
                    revision: 1,
                    view: Box::new(text_view("source"))
                }
            )
            .unwrap();
        let mut request = ReadTextRequest {
            session_id: 1,
            route_id: navigation.stack.last().unwrap().route_id,
            read: nanika_protocol::TextRead {
                document_id: "test.text".into(),
                revision: "revision".into(),
                index: 0
            }
            .into()
        };
        navigation.revoke_text("test.extension", 7, &Default::default());
        navigation.revoke_text(
            "other.extension",
            7,
            &nanika_protocol::TextInvalidation { documents: None }
        );
        navigation.revoke_text(
            "test.extension",
            8,
            &nanika_protocol::TextInvalidation { documents: None }
        );
        assert!(navigation.authorize_text_read(&request).is_ok());

        navigation.revoke_text(
            "test.extension",
            7,
            &nanika_protocol::TextInvalidation { documents }
        );
        assert!(navigation.authorize_text_read(&request).is_err());
        // A fresh publication can reauthorize unchanged bytes after a conservative
        // scope invalidation, but a reply admitted before revocation stays rejected.
        let route = navigation.stack.last_mut().unwrap();
        let admitted_revision = route.revision;
        route.snapshot.revision += 1;
        assert!(navigation.authorize_text_read(&request).is_ok());
        assert!(
            navigation
                .authorize_text_revision(request.route_id, admitted_revision)
                .is_err()
        );
        assert!(
            navigation
                .authorize_text_revision(request.route_id, admitted_revision + 1)
                .is_ok()
        );
        let View::Detail { detail } =
            std::sync::Arc::make_mut(&mut navigation.stack.last_mut().unwrap().snapshot.view)
        else {
            panic!("detail")
        };
        let DetailContent::Text { document, .. } = &mut detail.content else {
            panic!("text")
        };
        document.revision = "new".into();
        if let nanika_protocol::SourceRead::Text(read) = &mut request.read {
            read.revision = "new".into();
        }
        assert!(navigation.authorize_text_read(&request).is_ok());
    }
}

fn _extension(id: &str) -> nanika_host::RuntimeExtensionInfo {
    nanika_host::RuntimeExtensionInfo {
        preferred_window_size: Default::default(),
        resource_scope: None,
        id: id.into(),
        name: "Test extension".into(),
        name_search_values: vec!["Test extension".into()],
        configuration_search_values: Default::default(),
        enabled: true,
        pending: false,
        state: nanika_host::RuntimeExtensionState::Ready,
        instance_id: Some(1),
        lifecycle_error: None,
        configuration_error: None,
        icon: "icon.png".into(),
        icon_hash: None
    }
}

#[test]
fn completed_action_failure_keeps_the_view_and_retained_locales_in_navigation_snapshot() {
    let mut navigation = _input_navigation();
    let original = navigation.stack.last().unwrap().snapshot.clone();
    let error = nanika_host::OperationError::Extension {
        error: Box::new(
            nanika_localization::PreparedError::new(
                nanika_protocol::ProtocolError::new("external", "Original external explanation")
                    .with_detail("EACCES: fixture"),
                None,
                "macos"
            )
            .unwrap()
        )
    };
    navigation.clear_error();
    navigation.complete_operation(Err(error.clone()));
    let snapshot = navigation.snapshot();
    assert_eq!(snapshot.error, Some(error));
    let current = navigation.stack.last().unwrap();
    assert_eq!(current.route_id, original.route_id);
    assert_eq!(current.revision, original.revision);
    assert!(std::sync::Arc::ptr_eq(&current.view, &original.view));
    let serialized = serde_json::to_value(snapshot).unwrap();
    assert_eq!(
        serialized["error"]["error"]["messages"]["en"],
        "Original external explanation"
    );
    assert_eq!(
        serialized["error"]["error"]["error"]["detail"],
        "EACCES: fixture"
    );
    navigation.clear_error();
    assert!(navigation.snapshot().error.is_none());
}

#[test]
fn refresh_failures_retain_the_view_and_never_cross_authority_or_clear_action_failures() {
    use nanika_host::{OperationError, OperationErrorCode as Code};
    let mut session = SearchSession::new(
        7,
        tauri::ipc::Channel::new(|_| Ok(())),
        tauri::ipc::Channel::new(|_| Ok(()))
    );
    session.navigation = _input_navigation();
    let route = session.navigation.stack.last().unwrap().snapshot.clone();
    let mut state = DesktopRuntime {
        session: Some(session),
        ..Default::default()
    };
    let error = OperationError::with_detail(Code::ViewOperationFailed, "original refresh detail");
    for (session_id, mut invalid_route) in [(8, route.clone()), (7, route.clone())] {
        if session_id == 7 {
            invalid_route.instance_id += 1;
        }
        view_invalidation_delivery::apply_failure(
            &mut state,
            session_id,
            &invalid_route,
            error.clone()
        );
        assert!(
            state
                .session
                .as_ref()
                .unwrap()
                .navigation
                .snapshot()
                .error
                .is_none()
        );
    }
    view_invalidation_delivery::apply_failure(&mut state, 7, &route, error.clone());
    let navigation = &state.session.as_ref().unwrap().navigation;
    assert_eq!(navigation.snapshot().error, Some(error.clone()));
    assert!(std::sync::Arc::ptr_eq(
        &navigation.stack.last().unwrap().view,
        &route.view
    ));
    assert_eq!(navigation.stack.last().unwrap().revision, route.revision);
    view_invalidation_delivery::apply_completion(
        &mut state,
        7,
        &route,
        route.revision + 1,
        Some(text_view("fresh")),
        None
    );
    assert!(
        state
            .session
            .as_ref()
            .unwrap()
            .navigation
            .snapshot()
            .error
            .is_none()
    );
    view_invalidation_delivery::apply_failure(&mut state, 7, &route, error.clone());
    assert!(
        state
            .session
            .as_ref()
            .unwrap()
            .navigation
            .snapshot()
            .error
            .is_none(),
        "late failure cannot cross view revision"
    );
    let route = state
        .session
        .as_ref()
        .unwrap()
        .navigation
        .stack
        .last()
        .unwrap()
        .snapshot
        .clone();
    view_invalidation_delivery::apply_failure(&mut state, 7, &route, error);
    let action = OperationError::new(Code::InvocationUnconfirmed);
    state
        .session
        .as_mut()
        .unwrap()
        .navigation
        .complete_operation(Err(action.clone()));
    view_invalidation_delivery::apply_completion(
        &mut state,
        7,
        &route,
        route.revision + 1,
        Some(text_view("fresh again")),
        None
    );
    assert_eq!(
        state.session.as_ref().unwrap().navigation.snapshot().error,
        Some(action)
    );
    let navigation = &mut state.session.as_mut().unwrap().navigation;
    let before = navigation.revision;
    navigation.finish_refresh(route.route_id, Ok(None), None);
    assert_eq!(
        navigation.revision, before,
        "unchanged refresh cannot create a navigation revision"
    );
    state.session.as_mut().unwrap().navigation.clear_error();
    assert!(
        state
            .session
            .as_ref()
            .unwrap()
            .navigation
            .snapshot()
            .error
            .is_none()
    );
}

#[test]
fn returning_to_covered_text_requires_a_fresh_parent_publication() {
    let mut navigation = NavigationState::default();
    let extension = _extension("test.extension");
    navigation
        .apply(
            &extension,
            7,
            3,
            nanika_protocol::NavigationEffect::Push {
                view_id: "parent".into(),
                revision: 1,
                view: Box::new(text_view("source"))
            }
        )
        .unwrap();
    let parent = navigation.stack.last().unwrap().route_id;
    let request = ReadTextRequest {
        session_id: 1,
        route_id: parent,
        read: nanika_protocol::TextRead {
            document_id: "test.text".into(),
            revision: "revision".into(),
            index: 0
        }
        .into()
    };
    navigation
        .apply(
            &extension,
            7,
            3,
            nanika_protocol::NavigationEffect::Push {
                view_id: "child".into(),
                revision: 2,
                view: Box::new(text_view("child"))
            }
        )
        .unwrap();
    navigation.revoke_text(
        "test.extension",
        7,
        &nanika_protocol::TextInvalidation { documents: None }
    );
    navigation
        .apply(&extension, 7, 3, nanika_protocol::NavigationEffect::Pop)
        .unwrap();
    assert!(navigation.authorize_text_read(&request).is_err());
    navigation.finish_refresh(parent, Ok(Some((3, text_view("source")))), None);
    assert!(navigation.authorize_text_read(&request).is_ok());
    assert!(navigation.authorize_text_revision(parent, 1).is_err());
}

#[test]
fn dismissal_is_not_replayed_in_navigation_snapshots() {
    let mut navigation = _input_navigation();
    let before = serde_json::to_value(navigation.snapshot()).unwrap();
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Dismiss
        )
        .unwrap();
    let after = serde_json::to_value(navigation.snapshot()).unwrap();
    assert_eq!(before, after);
    assert!(after.get("dismissCount").is_none());
}

#[test]
fn promoting_an_owned_route_retains_identity_and_closes_sibling_routes_for_the_same_extension() {
    use nanika_protocol::NavigationEffect;
    let mut navigation = NavigationState::default();
    let foreign = _extension("foreign.extension");
    let extension = _extension("test.extension");
    navigation
        .apply(
            &foreign,
            1,
            3,
            NavigationEffect::Push {
                view_id: "foreign".into(),
                revision: 1,
                view: Box::new(text_view("foreign"))
            }
        )
        .unwrap();
    for view_id in ["providers", "conversation", "history"] {
        navigation
            .apply(
                &extension,
                7,
                3,
                NavigationEffect::Push {
                    view_id: view_id.into(),
                    revision: 1,
                    view: Box::new(text_view(view_id))
                }
            )
            .unwrap();
    }
    let foreign_route = navigation.stack[0].route_id;
    let conversation_route = navigation.stack[2].route_id;
    let history_route = navigation.stack[3].route_id;
    navigation
        .apply(
            &extension,
            7,
            3,
            NavigationEffect::Promote {
                view_id: "conversation".into()
            }
        )
        .unwrap();
    assert_eq!(
        navigation
            .stack
            .iter()
            .map(|route| route.route_id)
            .collect::<Vec<_>>(),
        vec![foreign_route, conversation_route]
    );
    assert!(
        !navigation
            .stack
            .iter()
            .any(|route| route.route_id == history_route)
    );
    for (extension, instance, generation, target) in [
        (_extension("foreign.extension"), 7, 3, "conversation"),
        (extension.clone(), 8, 3, "conversation"),
        (extension.clone(), 7, 4, "conversation"),
        (extension.clone(), 7, 3, "missing")
    ] {
        assert!(
            navigation
                .apply(
                    &extension,
                    instance,
                    generation,
                    NavigationEffect::Promote {
                        view_id: target.into()
                    }
                )
                .is_err()
        );
        assert_eq!(
            navigation
                .stack
                .iter()
                .map(|route| route.route_id)
                .collect::<Vec<_>>(),
            vec![foreign_route, conversation_route]
        );
    }
    navigation
        .apply(&extension, 7, 3, NavigationEffect::Pop)
        .unwrap();
    assert_eq!(navigation.stack.len(), 1);
    assert_eq!(navigation.stack[0].route_id, foreign_route);
}

#[test]
fn retain_live_routes_prunes_dead_routes_revocations_and_blocks_attachments() {
    let mut navigation = _input_navigation();
    let conversation = conversation_fixture::view();
    let route_id = 1;
    let attachment = nanika_protocol::ConversationPromptPart::File {
        id: "file-0".into(),
        name: "note.txt".into(),
        path: "/tmp/note.txt".into(),
        size: 4,
        image: false
    };
    navigation.replace_view(
        route_id,
        2,
        View::Conversation {
            conversation: Box::new(conversation.clone())
        }
    );
    navigation.revoke_text(
        "test.extension",
        1,
        &nanika_protocol::TextInvalidation { documents: None }
    );
    assert!(navigation.text_revocation_seq(route_id).is_some());
    let before = navigation.revision;
    assert!(navigation.retain_live_routes(|route| route.route_id != route_id));
    assert_eq!(navigation.revision, before + 1);
    assert!(navigation.stack.is_empty());
    assert!(navigation.text_revocation_seq(route_id).is_none());
    let Err(error) =
        navigation.authorize_attachments(route_id, &conversation.binding, &[attachment])
    else {
        panic!("closed route must reject attachment authorization");
    };
    assert_eq!(
        error,
        nanika_host::OperationError::new(nanika_host::OperationErrorCode::ViewChanged)
    );
}

#[test]
fn finish_refresh_none_clears_matching_revocation_and_preserves_newer_revocation() {
    let mut navigation = NavigationState::default();
    navigation
        .apply(
            &_extension("test.extension"),
            1,
            1,
            nanika_protocol::NavigationEffect::Push {
                view_id: "detail".into(),
                revision: 1,
                view: Box::new(text_view("source"))
            }
        )
        .unwrap();
    let route_id = navigation.stack.last().unwrap().route_id;
    let request = ReadTextRequest {
        session_id: 1,
        route_id,
        read: nanika_protocol::TextRead {
            document_id: "test.text".into(),
            revision: "revision".into(),
            index: 0
        }
        .into()
    };
    navigation.revoke_text(
        "test.extension",
        1,
        &nanika_protocol::TextInvalidation { documents: None }
    );
    let first_seq = navigation.text_revocation_seq(route_id);
    assert!(first_seq.is_some());
    assert!(navigation.authorize_text_read(&request).is_err());

    // A newer revocation arriving mid-refresh must survive Ok(None) for the older seq.
    navigation.revoke_text(
        "test.extension",
        1,
        &nanika_protocol::TextInvalidation { documents: None }
    );
    let second_seq = navigation.text_revocation_seq(route_id);
    assert_ne!(first_seq, second_seq);
    navigation.finish_refresh(route_id, Ok(None), first_seq);
    assert!(navigation.authorize_text_read(&request).is_err());

    // Completing refresh with the matching seq clears the stale revocation.
    navigation.finish_refresh(route_id, Ok(None), second_seq);
    assert!(navigation.authorize_text_read(&request).is_ok());
}
