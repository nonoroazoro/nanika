use nanika_protocol::{ConversationMessage, ConversationMessageRole, TextDocumentIndex};

/// Provider metadata with disposable disk-backed source text.
pub(crate) struct ChatMessage {
    pub id: u64,
    pub changed: u64,
    pub source_id: Option<String>,
    pub role: ConversationMessageRole,
    pub severity: Option<nanika_protocol::ConversationMessageSeverity>,
    pub explanation: Option<nanika_protocol::LocalizedText>,
    pub text: nanika_extension_chat::StoredText,
    pub index: TextDocumentIndex,
    pub label: Option<nanika_protocol::LocalizedText>,
    pub tool: Option<crate::chat_tool::ChatTool>,
    pub details: nanika_protocol::ConversationMessageDetails,
    pub attachments: Vec<(nanika_extension_chat::StoredText, TextDocumentIndex)>
}

impl ChatMessage {
    pub(crate) fn new(id: u64, role: ConversationMessageRole, text: &str) -> Self {
        let mut message = Self {
            id,
            changed: 1,
            source_id: None,
            role,
            severity: None,
            explanation: None,
            text: Default::default(),
            index: TextDocumentIndex::new(format!("message-{id}"), "1".into(), "").unwrap(),
            label: None,
            tool: None,
            details: Default::default(),
            attachments: Vec::new()
        };
        message.append(text, 1);
        message
    }

    pub(crate) fn reassign_id(&mut self, id: u64) {
        self.id = id;
        self.index.document.id = format!("message-{id}");
        for (position, (_, index)) in self.attachments.iter_mut().enumerate() {
            index.document.id = format!("attachment-{id}-{position}");
            if let Some(detail) = self.details.attachments.get_mut(position) {
                detail.source.id = index.document.id.clone();
            }
        }
    }

    pub(crate) fn append(&mut self, value: &str, revision: u64) {
        self.text.push_str(value);
        self.index
            .append(value, revision.to_string())
            .expect("text index exceeds addressable document size");
    }

    pub(crate) fn replace_native(
        &mut self,
        message: &nanika_extension_chat::ProviderMessage,
        revision: u64,
        append: bool
    ) {
        self.changed = revision;
        self.source_id = Some(message.id.clone());
        if append || !self.text.equals(&message.text) {
            if !append {
                self.text.clear();
                self.index = TextDocumentIndex::new(
                    format!("message-{}", self.id),
                    revision.to_string(),
                    ""
                )
                .unwrap();
            }
            if !append || !message.text.is_empty() {
                self.append(&message.text, revision);
            }
        }
        if let Some(status) = message.status {
            let interrupted = self.tool.as_ref().is_some_and(|tool| tool.interrupted);
            self.tool = Some(crate::chat_tool::ChatTool {
                status,
                interrupted
            });
        }
        if message.activity {
            self.details.activity = true;
        }
        if message.turn_id.is_some() {
            self.details.turn_id = message.turn_id.clone();
        }
        if message.timestamp.is_some() {
            self.details.timestamp = message.timestamp;
        }
        if append {
            return;
        }
        self.details.duration_ms = message.duration_ms;
        self.details.turn_duration_ms = message.turn_duration_ms;
        if message.summary.is_some() {
            self.details.summary = message.summary.clone();
        }
        self.attachments.clear();
        self.details.attachments.clear();
        for (position, attachment) in message.attachments.iter().take(8).enumerate() {
            if attachment.source.len() > 4_194_304 {
                continue;
            }
            if let Ok(index) = TextDocumentIndex::new(
                format!("attachment-{}-{position}", self.id),
                revision.to_string(),
                &attachment.source
            ) {
                if index.document.utf16_length > nanika_protocol::MAX_CONVERSATION_ATTACHMENT_CHARS
                {
                    continue;
                }
                self.details
                    .attachments
                    .push(nanika_protocol::ConversationAttachment {
                        label: attachment.label.chars().take(256).collect(),
                        source: index.document.clone()
                    });
                let mut source = nanika_extension_chat::StoredText::default();
                source.push_str(&attachment.source);
                self.attachments.push((source, index));
            }
        }
    }

    pub(crate) fn publication(&self) -> ConversationMessage {
        ConversationMessage {
            details: Some(self.details.clone()),
            id: self
                .source_id
                .clone()
                .unwrap_or_else(|| format!("message-{}", self.id)),
            role: self.role,
            severity: self.severity.or_else(|| {
                self.tool.as_ref().and_then(|tool| {
                    (tool.status == nanika_extension_chat::ProviderToolStatus::Failed)
                        .then_some(nanika_protocol::ConversationMessageSeverity::Error)
                })
            }),
            label: self.label.clone().or_else(|| {
                self.tool.as_ref().map(|tool| tool.label()).or_else(|| {
                    (self.role == ConversationMessageRole::System)
                        .then(|| nanika_protocol::message("conversation-error", []))
                })
            }),
            interrupted: self
                .tool
                .as_ref()
                .is_some_and(crate::chat_tool::ChatTool::is_interrupted),
            explanation: self.explanation.clone(),
            document: self.index.document.clone()
        }
    }
}
