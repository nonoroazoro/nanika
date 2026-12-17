use nanika_extension_sdk::{StateChange, StateClient, StateDocument, StateError, StateReconcile};
use nanika_protocol::{
    ExtensionStateRequest as Request, ExtensionStateResponse as Response, Message
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct _Doc {
    provider: Option<String>,
    selection: Option<String>
}

#[derive(Debug, Clone, Default)]
struct _Patch {
    provider: Option<String>,
    selection: Option<Option<String>>
}

impl StateDocument for _Doc {
    type Patch = _Patch;

    fn decode(_schema_version: u32, value: serde_json::Value) -> Result<Self, String> {
        let obj = value.as_object().ok_or("invalid state object")?;
        Ok(Self {
            provider: obj
                .get("provider")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            selection: obj
                .get("selection")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
    }

    fn encode(&self, pending: Option<&Self::Patch>) -> serde_json::Value {
        let provider = pending
            .and_then(|p| p.provider.as_ref())
            .or(self.provider.as_ref());
        let selection = match pending.and_then(|p| p.selection.as_ref()) {
            Some(sel) => sel.as_ref(),
            None => self.selection.as_ref()
        };
        let mut map = serde_json::Map::new();
        if let Some(provider) = provider {
            map.insert("provider".into(), serde_json::json!(provider));
        }
        if let Some(selection) = selection {
            map.insert("selection".into(), serde_json::json!(selection));
        }
        serde_json::Value::Object(map)
    }

    fn apply_patch(&mut self, patch: Self::Patch) {
        if let Some(provider) = patch.provider {
            self.provider = Some(provider);
        }
        if let Some(selection) = patch.selection {
            self.selection = selection;
        }
    }

    fn merge_patches(existing: &mut Self::Patch, incoming: Self::Patch) {
        if let Some(provider) = incoming.provider {
            existing.provider = Some(provider);
        }
        if let Some(selection) = incoming.selection {
            existing.selection = Some(selection);
        }
    }

    fn reconcile(&self, remote: &Self, pending: &Self::Patch) -> Result<StateReconcile, String> {
        if let Some(desired_sel) = &pending.selection
            && self.selection != remote.selection
            && desired_sel != &remote.selection
        {
            return Err("concurrent selection conflict".into());
        }
        let provider_ok = pending
            .provider
            .as_ref()
            .is_none_or(|p| remote.provider.as_ref() == Some(p));
        let sel_ok = pending
            .selection
            .as_ref()
            .is_none_or(|s| &remote.selection == s);
        if provider_ok && sel_ok {
            Ok(StateReconcile::AlreadyApplied)
        } else {
            Ok(StateReconcile::RetryWrite)
        }
    }
}

#[test]
fn coalesces_updates_and_reconciles_single_conflict() {
    let mut client = StateClient::<_Doc>::new("test-state");
    client.read().unwrap();
    let Some(Message::StateRequest {
        request_id,
        request: Request::Read {}
    }) = client.take_request()
    else {
        panic!("expected read");
    };
    assert_eq!(
        client.receive(
            &request_id,
            Response::Read {
                revision: 1,
                value: serde_json::json!({ "provider": "codex" }),
                schema_version: 1
            }
        ),
        Some(Ok(StateChange::Loaded))
    );
    assert!(client.loaded());

    // Start first replace, then queue two updates that coalesce behind it.
    client
        .update(_Patch {
            selection: Some(Some("s1".into())),
            ..Default::default()
        })
        .unwrap();
    let Some(Message::StateRequest {
        request_id: write_1,
        request: Request::Replace {
            expected_revision: 1,
            value
        }
    }) = client.take_request()
    else {
        panic!("expected replace");
    };
    assert_eq!(value["selection"], "s1");

    client
        .update(_Patch {
            provider: Some("claude".into()),
            ..Default::default()
        })
        .unwrap();
    client
        .update(_Patch {
            selection: Some(Some("s2".into())),
            ..Default::default()
        })
        .unwrap();
    assert!(client.has_queued());

    // Simulate conflict triggering a read reconciliation preserving pending desire.
    assert_eq!(
        client.receive(
            &write_1,
            Response::Conflict {
                current_revision: 2
            }
        ),
        None
    );
    let Some(Message::StateRequest {
        request_id: read_2,
        request: Request::Read {}
    }) = client.take_request()
    else {
        panic!("expected conflict read");
    };
    assert_eq!(
        client.receive(
            &read_2,
            Response::Read {
                revision: 2,
                value: serde_json::json!({ "provider": "codex" }),
                schema_version: 1
            }
        ),
        None
    );
    let Some(Message::StateRequest {
        request_id: write_2,
        request: Request::Replace {
            expected_revision: 2,
            value
        }
    }) = client.take_request()
    else {
        panic!("expected retried replace");
    };
    assert_eq!(value["selection"], "s1");
    assert_eq!(
        client.receive(&write_2, Response::Replaced { revision: 3 }),
        Some(Ok(StateChange::Saved))
    );

    // Coalesced patch now emits as revision 3 -> 4.
    let Some(Message::StateRequest {
        request_id: write_3,
        request: Request::Replace {
            expected_revision: 3,
            value
        }
    }) = client.take_request()
    else {
        panic!("expected coalesced replace");
    };
    assert_eq!(value["provider"], "claude");
    assert_eq!(value["selection"], "s2");
    assert_eq!(
        client.receive(&write_3, Response::Replaced { revision: 4 }),
        Some(Ok(StateChange::Saved))
    );
    assert_eq!(client.document().unwrap().selection.as_deref(), Some("s2"));
    assert_eq!(
        client.document().unwrap().provider.as_deref(),
        Some("claude")
    );
}

#[test]
fn rejects_double_conflict_reconcile_error_invalid_schema_unsafe_revision_and_supports_expire_retry()
 {
    let mut client = StateClient::<_Doc>::new("test-state");

    // Unsupported schema version rejected.
    client.read().unwrap();
    let Some(Message::StateRequest { request_id: r1, .. }) = client.take_request() else {
        panic!()
    };
    assert_eq!(
        client.receive(
            &r1,
            Response::Read {
                revision: 1,
                value: serde_json::json!({}),
                schema_version: 2
            }
        ),
        Some(Err(StateError::UnsupportedSchemaVersion))
    );

    // Unsafe revision (> 2^53 - 1) rejected.
    client.retry().unwrap();
    let Some(Message::StateRequest { request_id: r2, .. }) = client.take_request() else {
        panic!()
    };
    assert_eq!(
        client.receive(
            &r2,
            Response::Read {
                revision: 9_007_199_254_740_992,
                value: serde_json::json!({}),
                schema_version: 1
            }
        ),
        Some(Err(StateError::InvalidRevision))
    );

    // Valid load then expire/retry.
    client.read().unwrap();
    let Some(Message::StateRequest { request_id: r3, .. }) = client.take_request() else {
        panic!()
    };
    assert_eq!(
        client.receive(
            &r3,
            Response::Read {
                revision: 1,
                value: serde_json::json!({ "selection": "s1" }),
                schema_version: 1
            }
        ),
        Some(Ok(StateChange::Loaded))
    );
    client
        .update(_Patch {
            selection: Some(Some("s2".into())),
            ..Default::default()
        })
        .unwrap();
    assert!(client.expire());
    assert!(!client.pending());
    client.retry().unwrap();
    let Some(Message::StateRequest { request_id: r4, .. }) = client.take_request() else {
        panic!()
    };
    // Reconcile error when remote selection changed behind our back.
    assert_eq!(
        client.receive(
            &r4,
            Response::Read {
                revision: 2,
                value: serde_json::json!({ "selection": "s9" }),
                schema_version: 1
            }
        ),
        Some(Err(StateError::Reconcile(
            "concurrent selection conflict".into()
        )))
    );

    // Double Conflict fails cleanly.
    let mut c2 = StateClient::<_Doc>::new("c2");
    c2.read().unwrap();
    let Some(Message::StateRequest {
        request_id: id_a, ..
    }) = c2.take_request()
    else {
        panic!()
    };
    c2.receive(
        &id_a,
        Response::Read {
            revision: 1,
            value: serde_json::json!({}),
            schema_version: 1
        }
    )
    .unwrap()
    .unwrap();
    c2.update(_Patch {
        provider: Some("codex".into()),
        ..Default::default()
    })
    .unwrap();
    let Some(Message::StateRequest {
        request_id: id_b, ..
    }) = c2.take_request()
    else {
        panic!()
    };
    assert_eq!(
        c2.receive(
            &id_b,
            Response::Conflict {
                current_revision: 2
            }
        ),
        None
    );
    let Some(Message::StateRequest {
        request_id: id_c, ..
    }) = c2.take_request()
    else {
        panic!()
    };
    assert_eq!(
        c2.receive(
            &id_c,
            Response::Read {
                revision: 2,
                value: serde_json::json!({}),
                schema_version: 1
            }
        ),
        None
    );
    let Some(Message::StateRequest {
        request_id: id_d, ..
    }) = c2.take_request()
    else {
        panic!()
    };
    assert_eq!(
        c2.receive(
            &id_d,
            Response::Conflict {
                current_revision: 3
            }
        ),
        Some(Err(StateError::ConcurrentConflict))
    );
}

#[derive(Debug, Default, PartialEq)]
struct _MigratingDoc {
    decoded_version: u32
}

impl StateDocument for _MigratingDoc {
    type Patch = ();

    fn supports_schema_version(schema_version: u32) -> bool {
        matches!(schema_version, 1 | 2)
    }

    fn decode(schema_version: u32, _value: serde_json::Value) -> Result<Self, String> {
        Ok(Self {
            decoded_version: schema_version
        })
    }

    fn encode(&self, _pending: Option<&Self::Patch>) -> serde_json::Value {
        serde_json::json!({ "v": self.decoded_version })
    }

    fn apply_patch(&mut self, _patch: Self::Patch) {}

    fn merge_patches(_existing: &mut Self::Patch, _incoming: Self::Patch) {}

    fn reconcile(&self, _remote: &Self, _pending: &Self::Patch) -> Result<StateReconcile, String> {
        Ok(StateReconcile::RetryWrite)
    }
}

#[test]
fn state_client_passes_supported_schema_version_to_decode() {
    let mut client = StateClient::<_MigratingDoc>::new("migrating");
    client.read().unwrap();
    let Some(Message::StateRequest { request_id: r1, .. }) = client.take_request() else {
        panic!()
    };
    assert_eq!(
        client.receive(
            &r1,
            Response::Read {
                revision: 1,
                value: serde_json::json!({}),
                schema_version: 2
            }
        ),
        Some(Ok(StateChange::Loaded))
    );
    assert_eq!(client.document().map(|doc| doc.decoded_version), Some(2));

    client.read().unwrap();
    let Some(Message::StateRequest { request_id: r2, .. }) = client.take_request() else {
        panic!()
    };
    assert_eq!(
        client.receive(
            &r2,
            Response::Read {
                revision: 2,
                value: serde_json::json!({}),
                schema_version: 3
            }
        ),
        Some(Err(StateError::UnsupportedSchemaVersion))
    );
}
