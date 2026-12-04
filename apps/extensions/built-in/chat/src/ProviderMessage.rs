/// Provider-neutral native item, shared by streaming and historical windows.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ProviderMessage {
    pub id: String,
    pub role: nanika_protocol::ConversationMessageRole,
    pub text: String,
    pub timestamp: Option<i64>,
    pub duration_ms: Option<u64>,
    pub activity: bool,
    pub turn_id: Option<String>,
    pub turn_duration_ms: Option<u64>,
    pub summary: Option<nanika_protocol::LocalizedText>,
    pub status: Option<nanika_extension_chat::ProviderToolStatus>,
    pub attachments: Vec<crate::MessageAttachment>
}

impl ProviderMessage {
    pub fn new(id: String, role: nanika_protocol::ConversationMessageRole, text: String) -> Self {
        Self {
            id,
            role,
            text,
            timestamp: None,
            duration_ms: None,
            activity: false,
            turn_id: None,
            turn_duration_ms: None,
            summary: None,
            status: None,
            attachments: Vec::new()
        }
    }
}
