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

    pub fn activity_summary(key: &str, detail: &str) -> nanika_protocol::LocalizedText {
        nanika_protocol::message(
            key,
            [("detail".into(), compact_excerpt(detail, 200).into())]
        )
    }
}

/// Sanitizes metadata labels/errors by replacing control characters and bounding character length.
pub fn sanitize_metadata(value: &str, limit: usize) -> String {
    value
        .trim_matches(|ch: char| ch.is_whitespace() || ch.is_control())
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(limit)
        .collect()
}

/// Folds whitespace and control characters into a single-pass bounded excerpt.
pub fn compact_excerpt(text: &str, limit: usize) -> String {
    let mut excerpt = String::new();
    let mut pending_space = false;
    let mut count = 0;
    for ch in text.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        if ch.is_whitespace() {
            if !excerpt.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count == limit {
                excerpt.push('…');
                return excerpt;
            }
            excerpt.push(' ');
            count += 1;
            pending_space = false;
        }
        if count == limit {
            excerpt.push('…');
            return excerpt;
        }
        excerpt.push(ch);
        count += 1;
    }
    excerpt
}
