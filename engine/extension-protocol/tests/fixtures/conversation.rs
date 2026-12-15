use nanika_protocol::{
    Action, ConversationPermission, ConversationPermissionOption, ConversationPermissionOptionTone,
    ConversationTextInput, ConversationView, MAX_COMPOSER_CHARS
};

pub fn view() -> ConversationView {
    ConversationView {
        setup: None,
        icon: None,
        selects: vec![],
        binding: "session-binding".into(),
        title: "Native session".into(),
        summary: None,
        metadata: vec![],
        working: false,
        loading: None,
        transcript: nanika_protocol::TranscriptSource {
            id: "transcript-1".into(),
            revision: 1,
            count: 1
        },
        composer: ConversationTextInput {
            id: "composer".into(),
            action_id: "send".into(),
            placeholder: "Message".into(),
            completions: None,
            max_chars: MAX_COMPOSER_CHARS
        },
        rename: Some(ConversationTextInput {
            id: "rename".into(),
            action_id: "rename".into(),
            placeholder: "New title".into(),
            completions: None,
            max_chars: 256
        }),
        actions: vec![
            Action::primary("send", "Send"),
            Action::primary("rename", "Rename"),
            Action::primary("stop", "Stop"),
        ],
        disabled_reason: None,
        operation: None,
        permissions: vec![ConversationPermission {
            id: "permission-1".into(),
            description: "Read files in this workspace?".into(),
            details: None,
            options: vec![
                ConversationPermissionOption {
                    id: "allow-once".into(),
                    title: "Allow once".into(),
                    tone: ConversationPermissionOptionTone::Allow
                },
                ConversationPermissionOption {
                    id: "reject".into(),
                    title: "Reject".into(),
                    tone: ConversationPermissionOptionTone::Deny
                },
            ]
        }]
    }
}
