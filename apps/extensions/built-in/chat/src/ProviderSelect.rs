use nanika_protocol::{ConversationSelectPresentation, LocalizedText};

/// Provider-owned selectable configuration control, with opaque native values.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSelect {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<LocalizedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<ConversationSelectPresentation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub current_value: String,
    pub options: Vec<crate::ProviderChoice>
}

impl ProviderSelect {
    pub fn new(
        id: impl Into<String>,
        current_value: impl Into<String>,
        options: Vec<crate::ProviderChoice>
    ) -> Self {
        Self {
            id: id.into(),
            title: None,
            presentation: None,
            group: None,
            current_value: current_value.into(),
            options
        }
    }

    pub fn title(mut self, title: impl Into<LocalizedText>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn presentation(mut self, presentation: ConversationSelectPresentation) -> Self {
        self.presentation = Some(presentation);
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
}
