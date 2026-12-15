use super::*;
use nanika_extension_chat::ProviderPermissionDecision;

#[test]
fn permission_profiles_grant_only_requested_access_and_cancel_with_an_empty_profile() {
    let requested =
        json!({"network": {"enabled": true}, "fileSystem": {"write": ["/tmp/project"]}});
    let (sender, _) = futures_channel::mpsc::channel(8);
    let (request, _, choices) = super::request("thread", "item/permissions/requestApproval", json!({
        "itemId": "tool", "permissions": requested, "cwd": "/tmp/project", "reason": "Run project tooling"
    }), json!(3), sender).unwrap();
    assert_eq!(
        choices.description,
        message("permission-access", [("provider".into(), "Codex".into())])
    );
    assert_eq!(
        choices.labels,
        vec![
            message("permission-access-turn", []),
            message("permission-access-session", []),
            message("permission-access-decline", [])
        ]
    );
    assert!(request.options[0].name.contains("turn"));
    assert!(request.options[1].name.contains("session"));
    assert_eq!(
        choices.responses[0],
        json!({"permissions": requested, "scope": "turn"})
    );
    assert_eq!(
        choices.responses[1],
        json!({"permissions": requested, "scope": "session"})
    );
    assert_eq!(
        choices
            .resolve(Ok(ProviderPermissionDecision::Cancelled))
            .unwrap(),
        json!({"permissions": {}, "scope": "turn"})
    );
    assert!(
        choices
            .resolve(Ok(ProviderPermissionDecision::Selected("999".into())))
            .is_err()
    );
    let (sender, _) = futures_channel::mpsc::channel(8);
    assert!(
        super::request(
            "thread",
            "item/permissions/requestApproval",
            json!({"itemId": "tool", "permissions": {"unknownScope": true}}),
            json!(4),
            sender
        )
        .is_err()
    );
}

#[test]
fn file_consent_requires_matching_paths_and_retains_rename_destinations() {
    let item = json!({"changes": [
        {"path": "/tmp/before.txt", "kind": {"type": "update", "move_path": "/tmp/after.txt"}, "diff": "@@ native diff @@"},
        {"path": "/tmp/remove.txt", "kind": {"type": "delete"}, "diff": "@@ native diff @@"}
    ]});
    let scope = file_changes(&item).unwrap();
    assert_eq!(scope[0]["path"], "/tmp/before.txt");
    assert_eq!(scope[0]["kind"]["move_path"], "/tmp/after.txt");
    assert_eq!(scope[1]["kind"]["type"], "delete");
    assert!(scope[0].get("diff").is_none());
    let (sender, _) = futures_channel::mpsc::channel(8);
    assert!(
        super::request(
            "thread",
            "item/fileChange/requestApproval",
            json!({"itemId": "missing"}),
            json!(1),
            sender
        )
        .is_err()
    );
    let (sender, _) = futures_channel::mpsc::channel(8);
    let (request, _, _) = super::request(
        "thread",
        "item/fileChange/requestApproval",
        json!({"itemId": "tool", "fileChanges": scope, "grantRoot": "/tmp"}),
        json!(2),
        sender
    )
    .unwrap();
    assert_eq!(request.input["fileChanges"], scope);
}
