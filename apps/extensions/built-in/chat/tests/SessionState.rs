use nanika_extension_chat::{
    SavedProviderSession, SessionState, SessionStateChange, session::SessionLocator
};
use nanika_protocol::{
    ExtensionStateRequest as Request, ExtensionStateResponse as Response, Message
};
use serde_json::json;

#[test]
fn lost_acknowledgement_reconciles_the_same_native_id_without_another_write() {
    let mut state = _loaded();
    let selected = _selected();
    state.save(selected.clone()).unwrap();
    let (old_id, request) = _request(&mut state);
    assert!(matches!(
        request,
        Request::Replace {
            expected_revision: 0,
            ..
        }
    ));
    assert!(state.saved.is_none());
    assert!(state.expire());
    state.retry().unwrap();
    let (read_id, request) = _request(&mut state);
    assert!(matches!(request, Request::Read {}));
    assert!(
        state
            .receive(&old_id, Response::Replaced { revision: 1 })
            .is_none()
    );
    assert_eq!(
        state.receive(
            &read_id,
            Response::Read {
                schema_version: 1,
                revision: 1,
                value: json!({"selectedSession": selected, "preferredProvider": "codex"})
            }
        ),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.saved, Some(selected));
    assert!(state.take_request().is_none());
}

#[test]
fn concurrent_write_retry_is_bounded_and_keeps_selection_uncommitted() {
    let mut state = _loaded();
    state.save(_selected()).unwrap();
    let (id, _) = _request(&mut state);
    assert!(
        state
            .receive(
                &id,
                Response::Conflict {
                    current_revision: 1
                }
            )
            .is_none()
    );
    let (id, request) = _request(&mut state);
    assert!(matches!(request, Request::Read {}));
    assert!(
        state
            .receive(
                &id,
                Response::Read {
                    schema_version: 1,
                    revision: 1,
                    value: json!({})
                }
            )
            .is_none()
    );
    let (id, request) = _request(&mut state);
    assert!(matches!(
        request,
        Request::Replace {
            expected_revision: 1,
            ..
        }
    ));
    assert!(
        state
            .receive(
                &id,
                Response::Conflict {
                    current_revision: 2
                }
            )
            .unwrap()
            .is_err()
    );
    assert!(state.saved.is_none());
    assert!(state.take_request().is_none());
    assert!(state.save(_selected()).is_err());
}

#[test]
fn rejects_foreign_fields_and_inexact_revision_without_accepting_state() {
    for (revision, value) in [
        (0, json!({"transcript": "forbidden"})),
        (0, json!({"preferredProvider": "unknown"})),
        (
            0,
            json!({"selectedSession": {"session": {"sessionId": "a", "directory": "relative"}}})
        ),
        (9_007_199_254_740_992, json!({}))
    ] {
        let mut state = SessionState::default();
        state.read().unwrap();
        let (id, _) = _request(&mut state);
        assert!(
            state
                .receive(
                    &id,
                    Response::Read {
                        schema_version: 1,
                        revision,
                        value
                    }
                )
                .unwrap()
                .is_err()
        );
        assert!(state.save(_selected()).is_err());
    }
}

#[test]
fn installation_binding_does_not_match_another_native_data_root() {
    let selected = _selected();
    assert!(selected.matches(selected.provider, &selected.executable, &selected.data_root));
    assert!(!selected.matches(
        selected.provider,
        &selected.executable,
        &selected.data_root.join("other")
    ));
}

#[test]
fn manifest_admits_only_bounded_native_addresses() {
    let manifest =
        nanika_extension_package::parse_extension_manifest(include_str!("../manifest.jsonc"))
            .unwrap();
    let installed = nanika_extension_package::InstalledExtension::from_manifest(
        manifest,
        "program".into(),
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        false
    )
    .unwrap();
    let declaration = installed.state.unwrap();
    assert!(declaration.validate_value(&json!({})).is_ok());
    assert!(
        declaration
            .validate_value(&json!({"preferredProvider": "codex"}))
            .is_ok()
    );
    assert!(
        declaration
            .validate_value(&json!({"preferredProvider": "x".repeat(17)}))
            .is_err()
    );
    assert!(
        declaration
            .validate_value(&json!({"selectedSession": _selected()}))
            .is_ok()
    );
    for value in [
        json!({"transcript": "forbidden"}),
        json!({"selectedSession": {"title": "forbidden"}}),
        json!({"selectedSession": {"executable": "a".repeat(4097), "dataRoot": "root", "session": {"sessionId": "id", "directory": "dir"}}})
    ] {
        assert!(declaration.validate_value(&value).is_err());
    }
}

#[test]
fn failed_save_preserves_previous_locator_and_retry_reuses_desired_id() {
    let mut state = _loaded();
    let original = _selected();
    state.save(original.clone()).unwrap();
    let (id, _) = _request(&mut state);
    assert_eq!(
        state.receive(&id, Response::Replaced { revision: 1 }),
        Some(Ok(SessionStateChange::Saved))
    );
    let mut next = original.clone();
    next.session.session_id = "next-native-id".into();
    state.save(next.clone()).unwrap();
    let (id, _) = _request(&mut state);
    assert!(
        state
            .receive(
                &id,
                Response::Failed {
                    kind: nanika_protocol::ExtensionStateFailureKind::Storage
                }
            )
            .unwrap()
            .is_err()
    );
    assert_eq!(state.saved, Some(original.clone()));
    state.retry().unwrap();
    let (id, _) = _request(&mut state);
    assert!(
        state
            .receive(
                &id,
                Response::Read {
                    schema_version: 1,
                    revision: 1,
                    value: json!({"selectedSession": original, "preferredProvider": "codex"})
                }
            )
            .is_none()
    );
    let (id, request) = _request(&mut state);
    assert!(
        matches!(request, Request::Replace { expected_revision: 1, value } if value == json!({"selectedSession": next, "preferredProvider": "codex"}))
    );
    assert_eq!(
        state.receive(&id, Response::Replaced { revision: 2 }),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.saved, Some(next));
}

#[test]
fn provider_choice_is_durable_without_a_session_and_merges_a_concurrent_locator() {
    use nanika_extension_chat::Provider;
    let mut state = _loaded();
    state.select_provider(Provider::Claude).unwrap();
    let (claude_id, _) = _request(&mut state);
    let _ = state.receive(&claude_id, Response::Replaced { revision: 1 });
    state.select_provider(Provider::Codex).unwrap();
    let (id, request) = _request(&mut state);
    assert!(
        matches!(request, Request::Replace { expected_revision: 1, value } if value == json!({"preferredProvider": "codex"}))
    );
    assert_eq!(state.preferred, Some(Provider::Claude));
    state.receive(
        &id,
        Response::Conflict {
            current_revision: 2
        }
    );
    let (id, _) = _request(&mut state);
    let selected = _selected();
    // A native locator from the competing write must survive preference reconciliation.
    assert_eq!(
        state.receive(
            &id,
            Response::Read {
                schema_version: 1,
                revision: 2,
                value: json!({"selectedSession": selected, "preferredProvider": "codex"})
            }
        ),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.saved.as_ref(), Some(&selected));
    assert_eq!(state.preferred, Some(Provider::Codex));
    assert!(state.take_request().is_none());
    let mut next = selected.clone();
    next.session.session_id = "later-native".into();
    state.save(next.clone()).unwrap();
    let (_, request) = _request(&mut state);
    assert!(
        matches!(request, Request::Replace { value, .. } if value == json!({"selectedSession": next, "preferredProvider": "codex"}))
    );
}

#[test]
fn provider_write_lost_ack_is_reconciled_without_erasing_a_session() {
    use nanika_extension_chat::Provider;
    let mut state = _loaded();
    state.select_provider(Provider::Codex).unwrap();
    let (old, _) = _request(&mut state);
    assert!(state.expire());
    state.retry().unwrap();
    let (id, _) = _request(&mut state);
    assert!(
        state
            .receive(&old, Response::Replaced { revision: 1 })
            .is_none()
    );
    let selected = _selected();
    assert_eq!(
        state.receive(
            &id,
            Response::Read {
                schema_version: 1,
                revision: 2,
                value: json!({"preferredProvider": "codex", "selectedSession": selected})
            }
        ),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.preferred, Some(Provider::Codex));
    assert_eq!(state.saved, Some(selected));
    assert!(state.take_request().is_none());
}

#[test]
fn competing_locator_is_not_overwritten_without_an_explicit_retry() {
    let mut state = _loaded();
    let desired = _selected();
    state.save(desired.clone()).unwrap();
    let (id, _) = _request(&mut state);
    state.receive(
        &id,
        Response::Conflict {
            current_revision: 1
        }
    );
    let (id, _) = _request(&mut state);
    let mut competing = desired.clone();
    competing.session.session_id = "newer-selection".into();
    assert!(
        state
            .receive(
                &id,
                Response::Read {
                    schema_version: 1,
                    revision: 1,
                    value: json!({"selectedSession": competing, "preferredProvider": "codex"})
                }
            )
            .unwrap()
            .is_err()
    );
    assert_eq!(state.saved.as_ref(), Some(&competing));
    assert!(state.take_request().is_none());
    assert!(!state.pending());
    assert!(state.save(desired.clone()).is_err());

    state.retry().unwrap();
    let (id, request) = _request(&mut state);
    assert!(matches!(request, Request::Read {}));
    assert!(
        state
            .receive(
                &id,
                Response::Read {
                    schema_version: 1,
                    revision: 1,
                    value: json!({"selectedSession": competing, "preferredProvider": "codex"})
                }
            )
            .is_none()
    );
    let (_, request) = _request(&mut state);
    assert!(
        matches!(request, Request::Replace { expected_revision: 1, value }
        if value == json!({"selectedSession": desired, "preferredProvider": "codex"}))
    );
}

#[test]
fn unsupported_state_version_does_not_accept_or_overwrite_selection() {
    let mut state = SessionState::default();
    state.read().unwrap();
    let (id, _) = _request(&mut state);
    assert!(
        state
            .receive(
                &id,
                Response::Read {
                    schema_version: 2,
                    revision: 1,
                    value: json!({})
                }
            )
            .unwrap()
            .is_err()
    );
    assert!(!state.loaded());
    assert!(state.saved.is_none());
    assert!(state.take_request().is_none());
}

fn _loaded() -> SessionState {
    let mut state = SessionState::default();
    state.read().unwrap();
    let (id, _) = _request(&mut state);
    assert_eq!(
        state.receive(
            &id,
            Response::Read {
                schema_version: 1,
                revision: 0,
                value: json!({})
            }
        ),
        Some(Ok(SessionStateChange::Loaded))
    );
    state
}

fn _selected() -> SavedProviderSession {
    let root = std::env::current_dir().unwrap();
    SavedProviderSession {
        provider: nanika_extension_chat::Provider::Codex,
        executable: root.join("codex"),
        data_root: root.join("native"),
        session: SessionLocator {
            session_id: "native-123".into(),
            directory: root
        }
    }
}

fn _request(state: &mut SessionState) -> (String, Request) {
    match state.take_request().unwrap() {
        Message::StateRequest {
            request_id,
            request
        } => (request_id, request),
        _ => panic!("expected state request")
    }
}

#[test]
fn new_draft_clears_only_the_saved_locator_and_preserves_provider_choice() {
    let mut state = _loaded();
    state.save(_selected()).unwrap();
    let Message::StateRequest { request_id, .. } = state.take_request().unwrap() else {
        panic!()
    };
    state
        .receive(&request_id, Response::Replaced { revision: 1 })
        .unwrap()
        .unwrap();
    state.clear_selection().unwrap();
    let Message::StateRequest {
        request_id,
        request: Request::Replace { value, .. }
    } = state.take_request().unwrap()
    else {
        panic!()
    };
    assert!(value.get("selectedSession").is_none());
    assert!(state.saved.is_some());
    state
        .receive(&request_id, Response::Replaced { revision: 2 })
        .unwrap()
        .unwrap();
    assert!(state.saved.is_none());
}

#[test]
fn rapid_selections_coalesce_without_rejecting_newer_intent() {
    let mut state = _loaded();
    state.save(_selected()).unwrap();
    let (first, _) = _request(&mut state);
    state.clear_selection().unwrap();
    let mut latest = _selected();
    latest.session.session_id = "latest".into();
    state.save(latest.clone()).unwrap();
    assert!(state.take_request().is_none());
    assert_eq!(
        state.receive(&first, Response::Replaced { revision: 1 }),
        Some(Ok(SessionStateChange::Saved))
    );
    let (second, request) = _request(&mut state);
    let Request::Replace {
        value,
        expected_revision
    } = request
    else {
        panic!()
    };
    assert_eq!(expected_revision, 1);
    assert_eq!(value["selectedSession"]["session"]["sessionId"], "latest");
    assert_eq!(
        state.receive(&second, Response::Replaced { revision: 2 }),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.saved, Some(latest));
    assert!(!state.pending());
}

#[test]
fn initial_read_flushes_latest_selection_and_provider_intent() {
    let mut state = SessionState::default();
    state.read().unwrap();
    let (read_id, _) = _request(&mut state);
    state.save(_selected()).unwrap();
    state.clear_selection().unwrap();
    state
        .select_provider(nanika_extension_chat::Provider::Codex)
        .unwrap();
    assert_eq!(
        state.receive(
            &read_id,
            Response::Read {
                schema_version: 1,
                revision: 4,
                value: json!({"selectedSession": _selected()})
            }
        ),
        Some(Ok(SessionStateChange::Loaded))
    );
    let (write_id, write) = _request(&mut state);
    assert!(
        matches!(write, Request::Replace {expected_revision:4, value} if value == json!({"preferredProvider":"codex"}))
    );
    assert_eq!(
        state.receive(&write_id, Response::Replaced { revision: 5 }),
        Some(Ok(SessionStateChange::Saved))
    );
    assert!(state.saved.is_none());
    assert_eq!(
        state.preferred,
        Some(nanika_extension_chat::Provider::Codex)
    );
    assert!(state.take_request().is_none());
}

#[test]
fn conflict_reconciliation_syncs_mirror_fields_before_retry_write_acknowledgement() {
    use nanika_extension_chat::Provider;
    let mut state = _loaded();
    let remote = _selected();
    state.select_provider(Provider::Codex).unwrap();
    let (replace_id, _) = _request(&mut state);
    assert!(
        state
            .receive(
                &replace_id,
                Response::Conflict {
                    current_revision: 1
                }
            )
            .is_none()
    );
    let (read_id, _) = _request(&mut state);
    let mut competing = remote.clone();
    competing.session.session_id = "remote-other".into();
    // Remote has only selectedSession; preferredProvider triggers RetryWrite so receive returns None.
    assert!(
        state
            .receive(
                &read_id,
                Response::Read {
                    schema_version: 1,
                    revision: 1,
                    value: json!({"selectedSession": competing})
                }
            )
            .is_none()
    );
    assert_eq!(state.saved.as_ref(), Some(&competing));
    assert_eq!(state.preferred, None);
    let (retry_id, request) = _request(&mut state);
    assert!(matches!(
        request,
        Request::Replace {
            expected_revision: 1,
            ..
        }
    ));
    assert_eq!(
        state.receive(&retry_id, Response::Replaced { revision: 2 }),
        Some(Ok(SessionStateChange::Saved))
    );
    assert_eq!(state.preferred, Some(Provider::Codex));
    assert_eq!(state.saved, Some(competing));
}

#[test]
fn select_provider_rejects_unreconciled_state_after_timeout_without_leaking_sdk_error() {
    use nanika_extension_chat::Provider;
    let mut state = _loaded();
    state.select_provider(Provider::Codex).unwrap();
    let _ = _request(&mut state);
    assert!(state.expire());

    // Simulate reconciled _failed clearing via direct write expiry check: both matching and alternate
    // providers must be rejected with the SessionState contract message until retry().
    assert_eq!(
        state.select_provider(Provider::Codex),
        Err("Provider selection is not ready.")
    );
    assert_eq!(
        state.select_provider(Provider::Claude),
        Err("Provider selection is not ready.")
    );
}
