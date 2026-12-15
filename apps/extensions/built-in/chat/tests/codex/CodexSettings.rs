use super::*;
use nanika_extension_chat::ProviderChoice;

fn _spec(id: &str, name: &str) -> CodexModelSpec {
    CodexModelSpec {
        id: id.into(),
        name: name.into(),
        efforts: Vec::new(),
        default_effort: None
    }
}

#[test]
fn model_switch_preserves_intent_across_late_native_settings() {
    let snapshot = _snapshot();
    let mut settings = CodexSettings::new(snapshot.clone()).unwrap();
    settings._models = vec![_spec("model-b", "Model B")];
    settings.stage(Some("model-b"), None, None).unwrap();
    let params = settings.turn_params("native-thread", "hello".into());
    assert_eq!(params["model"], "model-b");
    assert!(params.get("cwd").is_none());
    assert!(params.get("approvalPolicy").is_none());
    assert!(params.get("approvalsReviewer").is_none());
    assert!(params.get("sandboxPolicy").is_none());
    assert!(settings.stage(Some("unknown-model"), None, None).is_err());
    assert!(settings.confirm(snapshot.clone()).unwrap().pending());
    let mut switched = snapshot.clone();
    switched["model"] = json!("model-b");
    settings.confirm(switched.clone()).unwrap();
    for field in ["cwd", "modelProvider"] {
        let mut invalid = switched.clone();
        invalid[field] = json!("unexpected");
        assert!(settings.confirm(invalid).is_err(), "{field}");
    }
    switched["sandbox"]["networkAccess"] = json!(true);
    assert!(!settings.confirm(switched).unwrap().pending());
}

#[test]
fn native_mode_retains_policy_while_metadata_only_shows_access_and_approval() {
    let mut settings = CodexSettings::new(_snapshot()).unwrap();
    assert_eq!(
        settings.modes().unwrap().current_mode_id.to_string(),
        "workspace-write"
    );
    let metadata = serde_json::to_value(settings.metadata().unwrap())
        .unwrap()
        .to_string();
    assert!(metadata.contains("context-sandbox"));
    assert!(metadata.contains("context-approval"));
    assert!(!metadata.contains("context-reviewer"));
    assert!(!metadata.contains("context-network"));
    assert!(!metadata.contains("context-writable-roots"));
    settings.stage(None, None, Some("read-only")).unwrap();
    let params = settings.turn_params("native-thread", "hello".into());
    assert_eq!(params["sandboxPolicy"]["type"], "readOnly");
    assert_eq!(params["approvalPolicy"], "on-request");
    let mut response = _snapshot();
    response["sandbox"] = json!({"type":"readOnly", "networkAccess":false});
    let mut unconfirmed = response.clone();
    unconfirmed["sandbox"]["networkAccess"] = json!(true);
    assert!(settings.confirm(unconfirmed).unwrap().pending());
    let readonly = settings.confirm(response).unwrap();
    assert_eq!(
        readonly.modes().unwrap().current_mode_id.to_string(),
        "read-only"
    );
    assert!(settings.stage(None, None, Some("invented-mode")).is_err());
}

fn _snapshot() -> Value {
    json!({"thread": {"id":"native-thread"}, "cwd":std::env::temp_dir(),
        "model":"model-a", "modelProvider":"openai", "approvalPolicy":"on-request", "approvalsReviewer":"user",
        "sandbox":{"type":"workspaceWrite", "writableRoots":[std::env::temp_dir().join("approved-root")], "networkAccess":false, "excludeSlashTmp":true, "excludeTmpdirEnvVar":true}})
}

#[test]
fn late_snapshot_cannot_consume_a_newer_model_choice() {
    let mut settings = CodexSettings::new(_snapshot()).unwrap();
    settings._models = vec![_spec("model-b", "B"), _spec("model-c", "C")];
    settings.stage(Some("model-c"), None, None).unwrap();
    let mut previous_turn = _snapshot();
    previous_turn["model"] = json!("model-b");
    let updated = settings.confirm(previous_turn).unwrap();
    assert_eq!(updated._snapshot["model"], "model-b");
    assert_eq!(updated.controls().unwrap()[0].current_value, "model-c");
    assert_eq!(
        updated.turn_params("native-thread", "next".into())["model"],
        "model-c"
    );
    assert!(updated.pending());
}

#[test]
fn reasoning_effort_stages_clamps_on_model_switch_and_confirms() {
    let mut snapshot = _snapshot();
    snapshot["reasoningEffort"] = json!("ultra");
    let mut settings = CodexSettings::new(snapshot.clone()).unwrap();
    settings._models = vec![
        CodexModelSpec {
            id: "model-a".into(),
            name: "Model A".into(),
            efforts: vec![
                ProviderChoice::new("low", "Low"),
                ProviderChoice::new("high", "High"),
                ProviderChoice::new("ultra", "Ultra"),
            ],
            default_effort: Some("high".into())
        },
        CodexModelSpec {
            id: "model-b".into(),
            name: "Model B".into(),
            efforts: vec![
                ProviderChoice::new("low", "Low"),
                ProviderChoice::new("medium", "Medium"),
            ],
            default_effort: Some("medium".into())
        },
    ];
    let initial_controls = settings.controls().unwrap();
    assert_eq!(initial_controls.len(), 2);
    assert_eq!(initial_controls[1].id, "effort");
    assert_eq!(initial_controls[1].current_value, "ultra");

    settings.stage(None, Some("low"), None).unwrap();
    assert_eq!(
        settings.turn_params("native-thread", "hi".into())["effort"],
        "low"
    );
    assert!(settings.confirm(snapshot.clone()).unwrap().pending());

    let mut confirmed_snapshot = snapshot.clone();
    confirmed_snapshot["reasoningEffort"] = json!("low");
    assert!(
        !settings
            .confirm(confirmed_snapshot.clone())
            .unwrap()
            .pending()
    );

    // Switching from model-a (ultra) to model-b (supports only low/medium) clamps to model-b default (medium).
    let mut ultra_settings = CodexSettings::new(snapshot).unwrap();
    ultra_settings._models = settings._models.clone();
    ultra_settings.stage(Some("model-b"), None, None).unwrap();
    let controls = ultra_settings.controls().unwrap();
    assert_eq!(controls[0].current_value, "model-b");
    assert_eq!(controls[1].current_value, "medium");
    assert_eq!(
        ultra_settings.turn_params("native-thread", "hi".into())["effort"],
        "medium"
    );
    assert!(ultra_settings.stage(None, Some("ultra"), None).is_err());

    // Staging a catalog model keeps the native custom model selectable in options so switching back works.
    let mut custom_snap = confirmed_snapshot;
    custom_snap["model"] = json!("custom-model");
    let mut custom_settings = CodexSettings::new(custom_snap).unwrap();
    custom_settings._models = settings._models;
    custom_settings
        .stage(Some("model-a"), Some("ultra"), None)
        .unwrap();
    let custom_controls = custom_settings.controls().unwrap();
    assert!(
        custom_controls[0]
            .options
            .iter()
            .any(|choice| choice.value == "custom-model"),
        "native custom model must remain selectable while a catalog model is staged"
    );
    custom_settings
        .stage(Some("custom-model"), None, None)
        .unwrap();
    assert_eq!(custom_settings._pending_effort.as_deref(), None);
}

#[test]
fn mid_turn_clamp_matching_native_stays_consistent_across_notification_and_commit() {
    let mut snapshot = _snapshot();
    snapshot["model"] = json!("model-a");
    snapshot["reasoningEffort"] = json!("low");
    let mut settings = CodexSettings::new(snapshot.clone()).unwrap();
    settings._models = vec![
        CodexModelSpec {
            id: "model-a".into(),
            name: "Model A".into(),
            efforts: vec![
                ProviderChoice::new("low", "Low"),
                ProviderChoice::new("medium", "Medium"),
                ProviderChoice::new("high", "High"),
            ],
            default_effort: Some("medium".into())
        },
        CodexModelSpec {
            id: "model-b".into(),
            name: "Model B".into(),
            efforts: vec![
                ProviderChoice::new("low", "Low"),
                ProviderChoice::new("medium", "Medium"),
            ],
            default_effort: Some("low".into())
        },
    ];
    // Pre-turn staged effort ("medium") while native snapshot is still "low".
    settings.stage(None, Some("medium"), None).unwrap();

    let mut overrides = MidTurnOverrides::default();
    let preview_high = overrides
        .apply_command(
            &settings,
            crate::session::SessionCommand::SetConfig {
                config: "effort".into(),
                value: "high".into()
            }
        )
        .unwrap();
    assert_eq!(preview_high.controls().unwrap()[1].current_value, "high");

    // Switching to model-b clamps "high" -> "low" (equal to native), matching preview.
    let preview_b = overrides
        .apply_command(
            &settings,
            crate::session::SessionCommand::SetConfig {
                config: "model".into(),
                value: "model-b".into()
            }
        )
        .unwrap();
    assert_eq!(preview_b.controls().unwrap()[0].current_value, "model-b");
    assert_eq!(preview_b.controls().unwrap()[1].current_value, "low");

    // Confirming Turn 1's "medium" effort mid-turn must not undo the clamped "low" intent on commit.
    let mut turn1_snap = snapshot;
    turn1_snap["reasoningEffort"] = json!("medium");
    settings = settings.confirm(turn1_snap).unwrap();
    overrides.reconcile(&settings);
    let committed = std::cell::RefCell::new(Vec::new());
    overrides
        .commit(&mut settings, "native-thread", &|ev| {
            committed.borrow_mut().push(ev);
            Ok(())
        })
        .unwrap();
    assert_eq!(committed.borrow().len(), 1);
    assert_eq!(settings.controls().unwrap()[1].current_value, "low");
    assert_eq!(
        settings.turn_params("native-thread", "next".into())["effort"],
        "low"
    );
}

#[test]
fn build_controls_retains_current_and_native_models_past_128_limit() {
    let specs: Vec<CodexModelSpec> = (0..128)
        .map(|i| _spec(&format!("m-{i:03}"), &format!("Model {i:03}")))
        .collect();
    let controls =
        super::super::models::build_controls(&specs, "m-127", Some("custom-native"), None);
    let values: Vec<&str> = controls[0]
        .options
        .iter()
        .map(|choice| choice.value.as_str())
        .collect();
    assert_eq!(values.len(), 128);
    assert!(values.contains(&"custom-native"));
    assert!(values.contains(&"m-127"));
}

#[test]
fn confirm_drops_incompatible_pending_effort_when_native_snapshot_switches_models() {
    let mut settings = CodexSettings::new(json!({
        "thread": { "id": "native-thread" },
        "cwd": std::env::temp_dir(),
        "model": "model-a",
        "modelProvider": "openai",
        "approvalPolicy": "on-request",
        "reasoningEffort": "medium",
        "sandbox": { "type": "workspaceWrite" }
    }))
    .unwrap();
    settings._models = vec![
        CodexModelSpec {
            id: "model-a".into(),
            name: "Model A".into(),
            efforts: vec![
                ProviderChoice::new("medium", "medium"),
                ProviderChoice::new("xhigh", "xhigh"),
            ],
            default_effort: Some("medium".into())
        },
        CodexModelSpec {
            id: "model-b".into(),
            name: "Model B".into(),
            efforts: vec![
                ProviderChoice::new("low", "low"),
                ProviderChoice::new("medium", "medium"),
            ],
            default_effort: Some("low".into())
        },
    ];
    settings.stage(None, Some("xhigh"), None).unwrap();
    assert!(settings.pending());

    let confirmed = settings
        .confirm(json!({
            "thread": { "id": "native-thread" },
            "cwd": std::env::temp_dir(),
            "model": "model-b",
            "modelProvider": "openai",
            "approvalPolicy": "on-request",
            "reasoningEffort": "low",
            "sandbox": { "type": "workspaceWrite" }
        }))
        .unwrap();
    assert!(!confirmed.pending());
    assert!(
        confirmed
            .turn_params("native-thread", "hello".into())
            .get("effort")
            .is_none()
    );
    assert_eq!(confirmed.controls().unwrap()[1].current_value, "low");
}
