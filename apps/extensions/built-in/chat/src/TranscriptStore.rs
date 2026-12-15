use std::collections::{BTreeSet, HashMap, VecDeque};

use crate::chat_message::ChatMessage;
use nanika_extension_chat::ProviderMessage;
use nanika_protocol::{
    ConversationMessageRole, ConversationMessageSeverity, LocalizedText, SourceChunk, SourceRead,
    TextChunk, TextRead, TranscriptEntry, TranscriptRead, TranscriptSource
};

/// Bounded conversation transcript storage, incremental replay staging, delta tracking and error
/// message recording. Keeps wire publication decoupled from internal message storage.
pub(crate) struct TranscriptStore {
    _messages: VecDeque<ChatMessage>,
    _positions: HashMap<String, usize>,
    _changes: BTreeSet<(u64, usize)>,
    _loading_session: Option<String>,
    _loading_messages: VecDeque<ChatMessage>,
    _loading_positions: HashMap<String, usize>,
    _next_message: u64,
    _transcript_revision: u64,
    _transcript_epoch: u64
}

impl Default for TranscriptStore {
    fn default() -> Self {
        Self {
            _messages: VecDeque::new(),
            _positions: HashMap::new(),
            _changes: BTreeSet::new(),
            _loading_session: None,
            _loading_messages: VecDeque::new(),
            _loading_positions: HashMap::new(),
            _next_message: 1,
            _transcript_revision: 1,
            _transcript_epoch: 1
        }
    }
}

impl TranscriptStore {
    #[cfg(test)]
    pub(crate) fn messages(&self) -> &VecDeque<ChatMessage> {
        &self._messages
    }

    pub(crate) fn is_loading_session(&self, session: &str) -> bool {
        self._loading_session.as_deref() == Some(session)
    }

    pub(crate) fn is_loading(&self) -> bool {
        self._loading_session.is_some()
    }

    pub(crate) fn begin_loading(&mut self, session: String) {
        self._loading_session = Some(session);
        self._loading_messages.clear();
        self._loading_positions.clear();
    }

    pub(crate) fn clear_loading(&mut self) {
        self._loading_session = None;
        self._loading_messages.clear();
        self._loading_positions.clear();
    }

    pub(crate) fn clear_all(&mut self) {
        self._messages.clear();
        self._positions.clear();
        self._changes.clear();
    }

    pub(crate) fn commit_loaded(&mut self, same_session: bool) {
        self._transcript_revision += 1;
        self._transcript_epoch += 1;
        let mut messages = std::mem::take(&mut self._loading_messages);
        let mut positions = std::mem::take(&mut self._loading_positions);
        if same_session {
            for mut pending in std::mem::take(&mut self._messages) {
                if pending.source_id.is_none() {
                    pending.reassign_id(self._next_message);
                    self._next_message += 1;
                    pending.changed = self._transcript_revision;
                    messages.push_back(pending);
                }
            }
            positions.clear();
            for (index, message) in messages.iter().enumerate() {
                if let Some(id) = &message.source_id {
                    positions.insert(id.clone(), index);
                }
            }
        }
        self._messages = messages;
        self._positions = positions;
        self._changes = self
            ._messages
            .iter()
            .enumerate()
            .map(|(index, message)| (message.changed, index))
            .collect();
        self._loading_session = None;
    }

    pub(crate) fn apply_message(
        &mut self,
        session: &str,
        active_session: Option<&str>,
        message: &ProviderMessage,
        append: bool
    ) {
        let replay = self.is_loading_session(session);
        if !replay && active_session != Some(session) {
            return;
        }
        if !replay {
            self._transcript_revision += 1;
        }
        let revision = self._transcript_revision + u64::from(replay);
        let messages = if replay {
            &mut self._loading_messages
        } else {
            &mut self._messages
        };
        let positions = if replay {
            &mut self._loading_positions
        } else {
            &mut self._positions
        };
        let existing = positions.get(&message.id).copied().or_else(|| {
            // Only unacknowledged local messages can be reconciled; native records keep their identity.
            if replay {
                return None;
            }
            messages.iter().position(|old| {
                old.source_id.is_none()
                    && old.role == message.role
                    && (old.text.is_empty() || message.role == ConversationMessageRole::User)
            })
        });
        if let Some(index) = existing {
            if !replay {
                self._changes.remove(&(messages[index].changed, index));
            }
            messages[index].replace_native(message, revision, append);
            if !replay {
                self._changes.insert((revision, index));
            }
            positions.insert(message.id.clone(), index);
        } else {
            let mut value = ChatMessage::new(self._next_message, message.role, "");
            self._next_message += 1;
            value.replace_native(message, revision, append);
            positions.insert(message.id.clone(), messages.len());
            if !replay {
                self._changes.insert((revision, messages.len()));
            }
            messages.push_back(value);
        }
    }

    pub(crate) fn apply_turn_timing(
        &mut self,
        session: &str,
        active_session: Option<&str>,
        turn_id: &str,
        duration_ms: Option<u64>
    ) {
        let replay = self.is_loading_session(session);
        if !replay && active_session != Some(session) {
            return;
        }
        if !replay {
            self._transcript_revision += 1;
        }
        let messages = if replay {
            &mut self._loading_messages
        } else {
            &mut self._messages
        };
        for (index, message) in messages.iter_mut().enumerate() {
            if message.details.turn_id.as_deref() == Some(turn_id) {
                if !replay {
                    self._changes.remove(&(message.changed, index));
                }
                message.details.turn_duration_ms = duration_ms;
                message.changed = self._transcript_revision + u64::from(replay);
                if !replay {
                    self._changes.insert((message.changed, index));
                }
            }
        }
    }

    pub(crate) fn mark_tools_interrupted(&mut self) {
        // Cancellation can omit final tool updates. Keep the native status, but do not
        // present an interrupted turn's unfinished tools as still executing.
        let mut bumped = false;
        for (index, message) in self._messages.iter_mut().enumerate() {
            if let Some(tool) = &mut message.tool
                && matches!(
                    tool.status,
                    nanika_extension_chat::ProviderToolStatus::Pending
                        | nanika_extension_chat::ProviderToolStatus::InProgress
                )
                && !tool.interrupted
            {
                if !bumped {
                    self._transcript_revision += 1;
                    bumped = true;
                }
                self._changes.remove(&(message.changed, index));
                tool.interrupted = true;
                message.changed = self._transcript_revision;
                self._changes.insert((message.changed, index));
            }
        }
    }

    pub(crate) fn push_user(&mut self, text: &str) {
        self._push(ConversationMessageRole::User, text);
    }

    pub(crate) fn record_error(&mut self, error: &str, explanation: Option<LocalizedText>) {
        // A failure replaces the empty assistant placeholder, never an existing reply.
        if self._messages.back().is_some_and(|message| {
            message.role == ConversationMessageRole::Assistant && message.text.is_empty()
        }) {
            if let Some(message) = self._messages.pop_back() {
                self._changes
                    .remove(&(message.changed, self._messages.len()));
                if let Some(id) = message.source_id {
                    self._positions.remove(&id);
                }
            }
            self._transcript_epoch += 1;
        }
        if self._messages.back().is_some_and(|message| {
            message.role == ConversationMessageRole::System && message.text.equals(error)
        }) {
            return;
        }
        self._push(ConversationMessageRole::System, error);
        let back = self._messages.back_mut().unwrap();
        // This is a newly observed failure, not a timestamp inferred for restored history.
        back.details.timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|elapsed| elapsed.as_secs() as i64);
        back.explanation = explanation;
        back.severity = Some(ConversationMessageSeverity::Error);
    }

    pub(crate) fn update_error_explanation(
        &mut self,
        error: &str,
        explanation: LocalizedText
    ) -> bool {
        let Some((index, message)) =
            self._messages
                .iter_mut()
                .enumerate()
                .rev()
                .find(|(_, message)| {
                    message.role == ConversationMessageRole::System
                        && message.explanation.is_none()
                        && message.text.equals(error)
                })
        else {
            return false;
        };
        self._transcript_revision += 1;
        self._changes.remove(&(message.changed, index));
        message.explanation = Some(explanation);
        message.changed = self._transcript_revision;
        self._changes.insert((message.changed, index));
        true
    }

    pub(crate) fn push_localized_error(&mut self, message: LocalizedText) {
        self._push(ConversationMessageRole::System, "");
        let back = self._messages.back_mut().unwrap();
        back.severity = Some(ConversationMessageSeverity::Error);
        back.label = Some(message);
    }

    pub(crate) fn source(&self, binding: &str) -> TranscriptSource {
        TranscriptSource {
            id: format!("{binding}-{}", self._transcript_epoch),
            revision: self._transcript_revision,
            count: self._messages.len()
        }
    }

    pub(crate) fn read_source(&self, binding: &str, request: &SourceRead) -> Option<SourceChunk> {
        let SourceRead::Transcript(read) = request else {
            return None;
        };
        let current = self.source(binding);
        if read.validate().is_err()
            || read.source().id != current.id
            || read.source().revision > current.revision
            || read.source().count > current.count
        {
            return None;
        }
        match read {
            TranscriptRead::Text { read, .. } => self.read(read).map(Into::into),
            TranscriptRead::Index {
                source,
                offset,
                since
            } => {
                let mut entries = Vec::new();
                let mut next = None;
                // Keep one latest revision per message, rather than an unbounded event log.
                // A streaming delta visits changed records only; full reads retain provider order.
                let changed: BTreeSet<usize> = if *since == 0 {
                    Default::default()
                } else {
                    self._changes
                        .range((
                            std::ops::Bound::Excluded((*since, usize::MAX)),
                            std::ops::Bound::Unbounded
                        ))
                        .map(|(_, ordinal)| *ordinal)
                        .filter(|ordinal| *ordinal >= *offset && *ordinal < source.count)
                        .collect()
                };
                let ordinals: Box<dyn Iterator<Item = usize>> = if *since == 0 {
                    Box::new(*offset..source.count)
                } else {
                    Box::new(changed.into_iter())
                };
                for ordinal in ordinals {
                    let message = &self._messages[ordinal];
                    if entries.len() == 64 {
                        next = Some(ordinal);
                        break;
                    }
                    let preview = if message.role == ConversationMessageRole::User {
                        let read = TextRead {
                            document_id: message.index.document.id.clone(),
                            revision: message.index.document.revision.clone(),
                            index: 0
                        };
                        self.read(&read)?.value.chars().take(256).collect()
                    } else {
                        String::new()
                    };
                    entries.push(TranscriptEntry {
                        ordinal,
                        message: message.publication(),
                        preview
                    });
                }
                Some(SourceChunk::Transcript {
                    source: source.clone(),
                    offset: *offset,
                    next,
                    entries
                })
            }
        }
    }

    pub(crate) fn read(&self, read: &TextRead) -> Option<TextChunk> {
        let id = read
            .document_id
            .strip_prefix("message-")
            .or_else(|| read.document_id.strip_prefix("attachment-"))?
            .split('-')
            .next()?
            .parse::<u64>()
            .ok()?;
        let position = self
            ._messages
            .binary_search_by_key(&id, |message| message.id)
            .ok()?;
        let message = &self._messages[position];
        message
            .index
            .range(read)
            .ok()
            .and_then(|range| message.text.read_range(range).ok())
            .map(|value| TextChunk {
                document_id: read.document_id.clone(),
                revision: read.revision.clone(),
                index: read.index,
                value
            })
            .or_else(|| {
                message.attachments.iter().find_map(|(source, index)| {
                    index
                        .range(read)
                        .ok()
                        .and_then(|range| source.read_range(range).ok())
                        .map(|value| TextChunk {
                            document_id: read.document_id.clone(),
                            revision: read.revision.clone(),
                            index: read.index,
                            value
                        })
                })
            })
    }

    fn _push(&mut self, role: ConversationMessageRole, text: &str) {
        self._transcript_revision += 1;
        self._messages
            .push_back(ChatMessage::new(self._next_message, role, text));
        self._messages.back_mut().unwrap().changed = self._transcript_revision;
        self._changes
            .insert((self._transcript_revision, self._messages.len() - 1));
        self._next_message += 1;
    }
}

#[cfg(test)]
#[path = "../tests/TranscriptStore.rs"]
mod tests;
