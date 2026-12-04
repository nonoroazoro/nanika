use super::*;

#[test]
fn model_switch_preserves_intent_across_late_native_settings() {
    let snapshot = _snapshot();
    let mut settings = CodexSettings::new(snapshot.clone()).unwrap();
    settings._models = vec![("model-b".into(), "Model B".into())];
    settings.stage(Some("model-b"), None).unwrap();
    let params = settings.turn_params("native-thread", "hello".into());
    assert_eq!(params["model"], "model-b");
    assert!(params.get("cwd").is_none());
    assert!(params.get("approvalPolicy").is_none());
    assert!(params.get("approvalsReviewer").is_none());
    assert!(params.get("sandboxPolicy").is_none());
    assert!(settings.stage(Some("unknown-model"), None).is_err());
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
    settings.stage(None, Some("read-only")).unwrap();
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
    assert!(settings.stage(None, Some("invented-mode")).is_err());
}

fn _snapshot() -> Value {
    json!({"thread": {"id":"native-thread"}, "cwd":std::env::temp_dir(),
        "model":"model-a", "modelProvider":"openai", "approvalPolicy":"on-request", "approvalsReviewer":"user",
        "sandbox":{"type":"workspaceWrite", "writableRoots":[std::env::temp_dir().join("approved-root")], "networkAccess":false, "excludeSlashTmp":true, "excludeTmpdirEnvVar":true}})
}

#[test]
fn late_snapshot_cannot_consume_a_newer_model_choice() {
    let mut settings = CodexSettings::new(_snapshot()).unwrap();
    settings._models = vec![
        ("model-b".into(), "B".into()),
        ("model-c".into(), "C".into()),
    ];
    settings.stage(Some("model-c"), None).unwrap();
    let mut previous_turn = _snapshot();
    previous_turn["model"] = json!("model-b");
    let updated = settings.confirm(previous_turn).unwrap();
    assert_eq!(updated._snapshot["model"], "model-b");
    assert_eq!(updated.config().unwrap().current_value, "model-c");
    assert_eq!(
        updated.turn_params("native-thread", "next".into())["model"],
        "model-c"
    );
    assert!(updated.pending());
}
