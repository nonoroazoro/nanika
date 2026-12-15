use super::ChatPermission;
use serde_json::json;

#[test]
fn command_approval_preserves_complete_command_and_working_directory() {
    let input = json!({"command": "printf 'hello world'\nprintf done", "cwd": "/tmp/工作 space"});
    assert_eq!(
        nanika_extension_chat::describe_permission_input(&input),
        "command:\nprintf 'hello world'\nprintf done\n\ncwd:\n/tmp/工作 space"
    );
}

#[test]
fn web_and_named_tool_approvals_render_readable_tool_and_url_lines() {
    let input = json!({"tool": "WebFetch", "url": "https://example.com/docs", "cwd": "/tmp/repo"});
    assert_eq!(
        nanika_extension_chat::describe_permission_input(&input),
        "cwd:\n/tmp/repo\n\ntool:\nWebFetch\n\nurl:\nhttps://example.com/docs"
    );
}

#[test]
fn unfamiliar_permission_fields_keep_their_complete_structure() {
    for input in [
        json!({"command": "echo ok", "cwd": "/tmp", "additional_scope": ["network"]}),
        json!({"command": ["sh", "-c", "echo ok"]}),
        json!("unstructured request"),
        json!(null)
    ] {
        let formatted = nanika_extension_chat::describe_permission_input(&input);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&formatted).unwrap(),
            input
        );
    }
}

#[test]
fn permission_details_are_complete_at_the_limit_and_rejected_beyond_it() {
    use nanika_extension_chat::ProviderPermissionDecision;

    for count in [2039, 2040] {
        let command = "测".repeat(count);
        let request = nanika_extension_chat::ProviderPermission {
            session_id: "native".into(),
            input: json!({"command": command}),
            options: vec![nanika_extension_chat::ProviderPermissionOption {
                id: "allow".into(),
                name: "Allow once".into(),
                tone: nanika_protocol::ConversationPermissionOptionTone::Allow
            }]
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        let responder = nanika_extension_chat::PermissionResponder::new(move |result| {
            sender.send(result).unwrap();
            Ok(())
        });
        let permission = ChatPermission::new(
            "request".into(),
            "native-request".into(),
            request,
            responder,
            nanika_protocol::message("permission-command", [("provider".into(), "Codex".into())]),
            vec![nanika_protocol::message("permission-allow-once", [])]
        );
        if count == 2039 {
            let permission = permission.unwrap();
            let details = permission.publication.details.as_deref().unwrap();
            assert_eq!(details.chars().count(), 2048);
            assert_eq!(details, format!("command:\n{command}"));
            assert!(receiver.try_recv().is_err());
            permission.cancel();
            assert!(matches!(
                receiver.recv().unwrap().unwrap(),
                ProviderPermissionDecision::Cancelled
            ));
        } else {
            assert!(permission.is_none());
            assert!(receiver.recv().unwrap().is_err());
        }
    }
}
