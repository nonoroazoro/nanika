use nanika_protocol::ConversationPromptPart;

/// Provider-neutral ordered content, including inline references to user-selected files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderPrompt {
    pub parts: Vec<ConversationPromptPart>
}

impl ProviderPrompt {
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .map(ConversationPromptPart::display_text)
            .collect()
    }
}

impl From<String> for ProviderPrompt {
    fn from(text: String) -> Self {
        Self {
            parts: vec![ConversationPromptPart::Text { text }]
        }
    }
}

impl From<&str> for ProviderPrompt {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}
