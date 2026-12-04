use nanika_protocol::ConversationPromptPart;
use serde_json::json;

#[test]
fn native_input_preserves_inline_order_without_rendering_markers() {
    let prompt = crate::ProviderPrompt {
        parts: vec![
            ConversationPromptPart::Text {
                text: "Compare ".into()
            },
            ConversationPromptPart::File {
                id: "image".into(),
                name: "image.png".into(),
                path: "/tmp/image.png".into(),
                size: 42,
                image: true
            },
            ConversationPromptPart::Text {
                text: " against ".into()
            },
            ConversationPromptPart::File {
                id: "log".into(),
                name: "log.txt".into(),
                path: "/tmp/log.txt".into(),
                size: 12,
                image: false
            },
        ]
    };
    assert_eq!(
        super::input(&prompt),
        vec![
            json!({"type":"text","text":"Compare ","text_elements":[]}),
            json!({"type":"localImage","path":"/tmp/image.png"}),
            json!({"type":"text","text":" against ","text_elements":[]}),
            json!({"type":"mention","name":"log.txt","path":"/tmp/log.txt"})
        ]
    );
}
