use nanika_protocol::{
    ConversationEvent, ConversationOperation, ConversationOperationState, Message,
    NavigationEffect, TextDocumentIndex, View, ViewEvent
};

#[path = "../../../../../engine/extension-protocol/tests/fixtures/conversation.rs"]
mod fixture;

/// Ordinary extension contract fixture. It has no provider, model calls or persistent transcript.
pub(crate) struct ConversationFixture {
    _view: nanika_protocol::ConversationView,
    _documents: Vec<(String, TextDocumentIndex)>,
    _revision: u64,
    _open: bool
}

impl ConversationFixture {
    pub(crate) fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mut fixture = Self::_new()?;
        let mut input = std::io::stdin().lock();
        let mut output = std::io::stdout().lock();
        while let Some(message) = nanika_protocol::read_frame(&mut input)? {
            for response in fixture._respond(message)? {
                nanika_protocol::write_frame(&mut output, &response)?;
            }
        }
        Ok(())
    }

    fn _new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut documents = Vec::new();
        for (index, text) in ["Hello", "Second message", "Third message"]
            .into_iter()
            .enumerate()
        {
            documents.push((
                text.to_owned(),
                TextDocumentIndex::new(format!("text-{index}"), "r1".into(), text)?
            ));
        }
        let mut view = fixture::view();
        view.transcript.count = 3;
        view.actions.push(nanika_protocol::Action::primary(
            "switch",
            "New conversation"
        ));
        let fixture = Self {
            _view: view,
            _documents: documents,
            _revision: 1,
            _open: false
        };
        Ok(fixture)
    }

    fn _respond(&mut self, message: Message) -> Result<Vec<Message>, Box<dyn std::error::Error>> {
        Ok(match message {
            Message::Query {
                request_id,
                generation,
                ..
            } => vec![Message::Snapshot {
                request_id,
                generation,
                complete: true,
                replace: true,
                removed: Vec::new(),
                entries: Vec::new()
            }],
            Message::Refresh {
                request_id,
                generation
            } => vec![Message::Refreshed {
                request_id,
                generation
            }],
            Message::Initialize { request_id, .. } => vec![Message::Initialized {
                request_id,
                protocol: nanika_protocol::PROTOCOL_NAME.into()
            }],
            Message::Invoke {
                request_id,
                generation,
                ..
            } => {
                self._open = true;
                vec![Message::Result {
                    request_id,
                    generation,
                    effect: NavigationEffect::Push {
                        view_id: "conversation".into(),
                        revision: self._revision,
                        view: Box::new(self._publication())
                    }
                }]
            }
            Message::ViewEvent {
                request_id,
                generation,
                view_id,
                event,
                ..
            } => {
                if !self._open || view_id != "conversation" {
                    vec![Self::_error(request_id, "Conversation is closed.")]
                } else {
                    self._event(request_id, generation, view_id, event)?
                }
            }
            Message::TextRead {
                request_id,
                generation,
                view_id,
                read
            } => {
                let chunk = if self._open && view_id == "conversation" {
                    self._read(&read)
                } else {
                    None
                };
                vec![match chunk {
                    Some(chunk) => Message::TextReadResult {
                        request_id,
                        generation,
                        chunk
                    },
                    None => Self::_error(request_id, "Text revision is unavailable.")
                }]
            }
            Message::ViewClose {
                request_id,
                view_id
            } => {
                self._open = false;
                // A late publication must not restore a route after its close has been admitted.
                vec![
                    Message::ViewsChanged {
                        text: Default::default()
                    },
                    Message::ViewClosed {
                        request_id,
                        view_id
                    },
                ]
            }
            Message::ConfigurationChanged { request_id, .. } => {
                vec![Message::ConfigurationApplied { request_id }]
            }
            _ => Vec::new()
        })
    }

    fn _event(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        event: ViewEvent
    ) -> Result<Vec<Message>, Box<dyn std::error::Error>> {
        let mut replies = Vec::new();
        if let ViewEvent::Conversation { event } = event {
            if let Err(error) = event.validate_for(&self._view) {
                return Ok(vec![Self::_error(request_id, &error)]);
            }
            match event {
                ConversationEvent::PromptSubmitted {
                    control_id,
                    submission_id,
                    parts,
                    ..
                } => {
                    let text = parts
                        .iter()
                        .map(nanika_protocol::ConversationPromptPart::display_text)
                        .collect();
                    if let Some(invalidation) = self._submit(&control_id, submission_id, text)? {
                        replies.push(invalidation);
                    }
                }
                ConversationEvent::TextSubmitted {
                    control_id,
                    submission_id,
                    text,
                    ..
                } => {
                    if let Some(invalidation) = self._submit(&control_id, submission_id, text)? {
                        replies.push(invalidation);
                    }
                }
                ConversationEvent::OptionSelected {
                    control_id,
                    submission_id,
                    value,
                    ..
                } => {
                    if let Some(select) = self
                        ._view
                        .selects
                        .iter_mut()
                        .find(|select| select.id == control_id)
                    {
                        select.selected_value = value;
                    }
                    self._view.operation = Some(ConversationOperation {
                        submission_id,
                        state: ConversationOperationState::Completed {}
                    });
                }
                ConversationEvent::PermissionSelected { request_id, .. } => self
                    ._view
                    .permissions
                    .retain(|permission| permission.id != request_id),
                ConversationEvent::ActionInvoked {
                    action_id,
                    submission_id,
                    ..
                } => {
                    if action_id == "switch" {
                        self._view.binding = format!("session-{}", self._revision);
                        self._view.permissions.clear();
                        self._view.transcript.id = self._view.binding.clone();
                    }
                    self._view.operation = Some(ConversationOperation {
                        submission_id,
                        state: ConversationOperationState::Completed {}
                    });
                }
            }
        }
        self._revision += 1;
        replies.push(Message::ViewUpdated {
            request_id,
            generation,
            view_id,
            revision: self._revision,
            effect: NavigationEffect::None,
            view: Some(self._publication())
        });
        Ok(replies)
    }

    fn _submit(
        &mut self,
        control_id: &str,
        submission_id: std::num::NonZeroU32,
        text: String
    ) -> Result<Option<Message>, Box<dyn std::error::Error>> {
        let mut invalidation = None;
        let rename = control_id == "rename";
        if rename {
            self._view.title = text.into();
        } else {
            let index =
                TextDocumentIndex::new("text-0".into(), format!("r{}", self._revision + 1), &text)?;
            self._documents[0] = (text, index);
            self._view.transcript.revision += 1;
            invalidation = Some(Message::ViewsChanged {
                text: nanika_protocol::TextInvalidation {
                    documents: Some(vec!["text-0".into()])
                }
            });
        }
        self._view.operation = Some(ConversationOperation {
            submission_id,
            state: if rename {
                ConversationOperationState::Completed {}
            } else {
                ConversationOperationState::Admitted {}
            }
        });
        Ok(invalidation)
    }

    fn _read(&self, read: &nanika_protocol::SourceRead) -> Option<nanika_protocol::SourceChunk> {
        use nanika_protocol::{SourceChunk, SourceRead, TranscriptEntry, TranscriptRead};
        let SourceRead::Transcript(read) = read else {
            return None;
        };
        if read.source().id != self._view.transcript.id
            || read.source().revision > self._view.transcript.revision
        {
            return None;
        }
        match read {
            TranscriptRead::Text { read, .. } => self
                ._documents
                .iter()
                .find_map(|(text, index)| index.read(text, read).ok())
                .map(Into::into),
            TranscriptRead::Index { source, offset, .. } => {
                let entries = self
                    ._documents
                    .iter()
                    .enumerate()
                    .skip(*offset)
                    .take(64)
                    .map(|(ordinal, (text, index))| TranscriptEntry {
                        ordinal,
                        preview: text.chars().take(256).collect(),
                        message: nanika_protocol::ConversationMessage {
                            details: None,
                            id: format!("message-{ordinal}"),
                            role: nanika_protocol::ConversationMessageRole::Assistant,
                            severity: None,
                            label: None,
                            explanation: None,
                            document: index.document.clone()
                        }
                    })
                    .collect();
                Some(SourceChunk::Transcript {
                    source: source.clone(),
                    offset: *offset,
                    next: None,
                    entries
                })
            }
        }
    }

    fn _publication(&self) -> View {
        View::Conversation {
            conversation: Box::new(self._view.clone())
        }
    }

    fn _error(request_id: String, message: &str) -> Message {
        Message::Error {
            request_id: Some(request_id),
            error: nanika_protocol::ProtocolError::new("fixture.conversation", message)
        }
    }
}
