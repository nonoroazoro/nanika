use crate::chat_message::ChatMessage;
use nanika_extension_chat::session::{SessionCommand, SessionEvent};
use nanika_protocol::{
    Action, ConversationEvent, ConversationMessageRole, ConversationOperation,
    ConversationOperationState, ConversationTextInput, ConversationView, TextChunk, TextRead, View,
    message
};
use std::collections::VecDeque;

pub(crate) struct ChatConversation {
    pub(crate) provider: nanika_extension_chat::Provider,
    pub(crate) connection_changed: bool,
    pub(crate) retry_connection: bool,
    pub(crate) switch_provider: bool,
    pub(crate) use_default_directory: bool,
    _needs_directory: bool,
    _disconnected: bool,
    pub(crate) context: crate::chat_context::ChatContext,
    pub open: bool,
    pub revision: u64,
    pub commands: VecDeque<SessionCommand>,
    pub retry_state: bool,
    _state_failed: bool,
    _session: Option<String>,
    _title: String,
    _connecting: bool,
    _history: crate::chat_history::ChatHistory,
    _history_open: bool,
    _modes: crate::chat_modes::ChatModes,
    _modes_open: bool,
    _models: crate::chat_models::ChatModels,
    _loading_session: Option<String>,
    _loading_messages: VecDeque<ChatMessage>,
    _loading_title: String,
    _error: Option<String>,
    _operation: Option<ConversationOperation>,
    _messages: VecDeque<ChatMessage>,
    _positions: std::collections::HashMap<String, usize>,
    _changes: std::collections::BTreeSet<(u64, usize)>,
    _loading_positions: std::collections::HashMap<String, usize>,
    _next_message: u64,
    _transcript_revision: u64,
    _transcript_epoch: u64,
    _submission: u32,
    _permissions: Vec<crate::chat_permission::ChatPermission>,
    _next_permission: u64,
    _binding: String,
    _binding_epoch: u64,
    _owner: u64,
    _next_request: u32,
    _requests: std::collections::BTreeMap<u32, (String, u32)>,
    _prompts: std::collections::HashSet<u32>,
    _renames: std::collections::HashSet<u32>
}

impl Default for ChatConversation {
    fn default() -> Self {
        Self {
            provider: nanika_extension_chat::Provider::Codex,
            connection_changed: false,
            context: Default::default(),
            retry_connection: false,
            switch_provider: false,
            use_default_directory: false,
            _needs_directory: false,
            _disconnected: false,
            open: true,
            revision: 1,
            commands: VecDeque::new(),
            retry_state: false,
            _state_failed: false,
            _session: None,
            _title: "Codex".into(),
            _connecting: true,
            _history: Default::default(),
            _history_open: false,
            _modes: Default::default(),
            _modes_open: false,
            _models: Default::default(),
            _loading_session: None,
            _loading_messages: VecDeque::new(),
            _loading_title: "Codex".into(),
            _error: None,
            _operation: None,
            _messages: VecDeque::new(),
            _positions: Default::default(),
            _changes: Default::default(),
            _loading_positions: Default::default(),
            _next_message: 1,
            _transcript_revision: 1,
            _transcript_epoch: 1,
            _submission: 0,
            _permissions: Vec::new(),
            _next_permission: 1,
            _binding: format!(
                "{}-conversation",
                nanika_extension_chat::Provider::Codex.id()
            ),
            _binding_epoch: 1,
            _owner: 0,
            _next_request: 0,
            _requests: Default::default(),
            _prompts: Default::default(),
            _renames: Default::default()
        }
    }
}

impl ChatConversation {
    pub(crate) fn native_session(&self) -> Option<&str> {
        self._session.as_deref()
    }

    pub(crate) fn binding(&self) -> &str {
        &self._binding
    }

    pub(crate) fn last_operation_submission(&self) -> Option<std::num::NonZeroU32> {
        self._operation
            .as_ref()
            .map(|operation| operation.submission_id)
    }

    pub(crate) fn acknowledge_replacement(
        &mut self,
        submission_id: std::num::NonZeroU32,
        previous_binding: String
    ) {
        self._operation = Some(ConversationOperation {
            submission_id,
            state: ConversationOperationState::Replaced { previous_binding }
        });
    }

    pub(crate) fn fresh_draft(&self, directory: std::path::PathBuf, owner: u64) -> Self {
        let mut draft = Self {
            provider: self.provider,
            context: self.context.clone(),
            _title: self.provider.name().into(),
            _loading_title: self.provider.name().into(),
            ..Self::default()
        };
        if directory.as_os_str().is_empty() {
            draft.choose_directory();
        } else {
            draft.context.directory = Some(directory);
        }
        draft.context.policy.clear();
        draft._models = self._models.clone();
        draft._connecting = false;
        draft._owner = owner;
        draft._binding = format!("{}-conversation-{owner}-1", self.provider.id());
        draft.revision = self.revision + 1;
        draft
    }

    pub(crate) fn loading_title(&self) -> &str {
        &self._loading_title
    }

    pub(crate) fn set_loading_title(&mut self, title: impl Into<String>) {
        self._loading_title = title.into();
    }

    pub(crate) fn needs_directory(&self) -> bool {
        self._needs_directory
    }

    pub(crate) fn choose_directory(&mut self) {
        self._needs_directory = true;
        self._disconnected = false;
        self._error = None;
        self.context.directory = None;
        self.revision += 1;
    }
    pub(crate) fn has_background_work(&self) -> bool {
        !self._prompts.is_empty() || !self._renames.is_empty()
    }

    pub(crate) fn reopen(&mut self) {
        if !self.open {
            // A new host route starts a fresh submission sequence. Retain the native turn and text.
            self._rebind();
            self.open = true;
            self.revision += 1;
        }
    }

    pub(crate) fn publication_for(&self, view_id: &str) -> View {
        match view_id {
            "history" => self._history.publication(self.provider),
            "modes" => self._modes.publication(self.provider),
            _ => self._conversation_publication()
        }
    }

    /// Navigation belongs to the Chat route, not to an individual native session.
    pub(crate) fn transfer_history(&mut self, target: &mut Self) {
        std::mem::swap(&mut self._history, &mut target._history);
        std::mem::swap(&mut self._history_open, &mut target._history_open);
        while let Some(index) = self
            .commands
            .iter()
            .position(|command| command.is_read_only())
        {
            target
                .commands
                .push_back(self.commands.remove(index).unwrap());
        }
    }

    #[cfg(test)]
    pub(crate) fn show_history(&mut self) {
        self._history_open = true;
    }

    pub(crate) fn close_history(&mut self) {
        self._history_open = false;
        self._modes_open = false;
    }

    pub(crate) fn publication(&self) -> View {
        if self._history_open {
            return self._history.publication(self.provider);
        }
        if self._modes_open {
            return self._modes.publication(self.provider);
        }
        self._conversation_publication()
    }

    fn _conversation_publication(&self) -> View {
        let mut send = Action::primary("send", message("conversation-send", []));
        send.icon = Some(nanika_protocol::ActionIcon::ArrowUp);
        send.enabled = true;
        let mut stop = Action::primary("stop", message("conversation-stop", []));
        stop.icon = Some(nanika_protocol::ActionIcon::Square);
        stop.enabled = !self._prompts.is_empty();
        let mut rename = Action::primary("rename", message("conversation-rename", []));
        rename.icon = Some(nanika_protocol::ActionIcon::Pencil);
        rename.enabled = true;
        let mut new = Action::primary("new", message("conversation-new", []));
        new.icon = Some(nanika_protocol::ActionIcon::Plus);
        new.enabled = true;
        let mut history = Action::primary("history", message("action-open-history", []));
        history.icon = Some(nanika_protocol::ActionIcon::History);
        history.enabled = true;
        let providers = Action::primary("providers", message("action-switch-provider", []));
        let mut actions = vec![send, stop, rename, new, history, providers];
        if self._needs_directory && !self.connection_changed {
            actions.push(Action::primary(
                "use-default-directory",
                message("conversation-new", [])
            ));
        }
        if (self.connection_changed
            || self
                ._error
                .as_deref()
                .is_some_and(_retryable_connection_error))
            && (!self._needs_directory || self.connection_changed)
            && !self._state_failed
            && self._prompts.is_empty()
        {
            let mut retry = Action::primary("recover", message("conversation-recover", []));
            retry.icon = Some(nanika_protocol::ActionIcon::RotateCw);
            actions.push(retry);
        }
        if self._state_failed {
            let mut retry = Action::primary("retry-state", message("conversation-retry-state", []));
            retry.icon = Some(nanika_protocol::ActionIcon::RotateCw);
            actions.push(retry);
        }
        View::Conversation {
            conversation: Box::new(ConversationView {
                selects: self
                    ._models
                    .control(true, self.provider)
                    .map(|mut select| {
                        select.summary_index = Some(u8::from(self.context.directory.is_some()));
                        select
                    })
                    .into_iter()
                    .collect(),
                binding: self._binding.clone(),
                title: self._title.clone().into(),
                setup: (self._needs_directory && !self.connection_changed).then(|| {
                    nanika_protocol::ViewSetup {
                        title: message("setup-directory-title", []),
                        description: message("setup-directory-description", []),
                        primary_action_id: "use-default-directory".into(),
                        secondary_action_ids: vec!["history".into()]
                    }
                }),
                summary: Some(self.context.summary(self.provider)),
                metadata: if self.context.directory.is_some() || self._session.is_some() {
                    let mut metadata = self.context.metadata(self.provider);
                    metadata.push(nanika_protocol::ViewMetadata {
                        copyable: None,
                        title: message("context-provider", []),
                        value: self.provider.name().into()
                    });
                    if let Some(session) = &self._session {
                        metadata.push(nanika_protocol::ViewMetadata {
                            copyable: Some(true),
                            title: message("context-conversation-id", []),
                            value: session.clone().into()
                        });
                    }
                    metadata
                } else {
                    Vec::new()
                },
                working: !self._prompts.is_empty(),
                loading: (self._connecting
                    && self._session.is_none()
                    && !self._needs_directory
                    && !self._disconnected
                    && !self._state_failed
                    && self._error.is_none())
                .then(|| {
                    if self._loading_session.is_some() {
                        message("conversation-restoring", [])
                    } else {
                        message(
                            "conversation-connecting",
                            [("provider".into(), self.provider.name().into())]
                        )
                    }
                }),
                transcript: self.transcript_source(),
                composer: ConversationTextInput {
                    id: "composer".into(),
                    action_id: "send".into(),
                    placeholder: message(
                        "conversation-placeholder",
                        [("provider".into(), self.provider.name().into())]
                    ),
                    completions: self
                        .provider
                        .adapter()
                        .ok()
                        .map(|adapter| adapter.completions()),
                    max_chars: nanika_protocol::MAX_COMPOSER_CHARS
                },
                rename: Some(ConversationTextInput {
                    id: "rename".into(),
                    action_id: "rename".into(),
                    placeholder: message("conversation-rename-placeholder", []),
                    completions: None,
                    max_chars: 256
                }),
                actions,
                disabled_reason: None,
                operation: self._operation.clone(),
                permissions: self
                    ._permissions
                    .iter()
                    .map(|permission| permission.publication.clone())
                    .collect()
            })
        }
    }

    pub(crate) fn event(&mut self, event: ConversationEvent) -> Result<(), String> {
        let View::Conversation { conversation } = self.publication() else {
            return Err("conversation is not visible".into());
        };
        event.validate_for(&conversation)?;
        let (event, parts) = match event {
            ConversationEvent::PromptSubmitted {
                binding,
                control_id,
                submission_id,
                parts
            } => {
                let text = parts
                    .iter()
                    .map(nanika_protocol::ConversationPromptPart::display_text)
                    .collect();
                (
                    ConversationEvent::TextSubmitted {
                        binding,
                        control_id,
                        submission_id,
                        text
                    },
                    Some(parts)
                )
            }
            event => (event, None)
        };
        match event {
            ConversationEvent::TextSubmitted {
                submission_id,
                text,
                control_id,
                ..
            } => {
                use nanika_extension_chat::ProviderInput;
                let input = if control_id == "rename" {
                    ProviderInput::Rename(text.clone())
                } else {
                    match self
                        .provider
                        .adapter()
                        .map_err(|error| error.to_string())?
                        .parse_input(&nanika_extension_chat::ProviderPrompt {
                            parts: parts.unwrap_or_else(|| {
                                vec![nanika_protocol::ConversationPromptPart::Text {
                                    text: text.clone()
                                }]
                            })
                        }) {
                        Ok(input) => input,
                        Err(error) => {
                            // Surface provider command/argument rejections explicitly in the
                            // conversation stream and preserve the user's draft for correction.
                            self._admit(submission_id)?;
                            self._record_error(&error);
                            self._operation = Some(ConversationOperation {
                                submission_id,
                                state: ConversationOperationState::Failed {
                                    message: error.into()
                                }
                            });
                            self.revision += 1;
                            return Ok(());
                        }
                    }
                };
                let (title, text) = match input {
                    ProviderInput::Permissions => {
                        self._admit(submission_id)?;
                        self._modes_open = true;
                        self.revision += 1;
                        return Ok(());
                    }
                    ProviderInput::New | ProviderInput::History => {
                        return self.event(ConversationEvent::ActionInvoked {
                            binding: conversation.binding.clone(),
                            submission_id,
                            action_id: if matches!(input, ProviderInput::New) {
                                "new"
                            } else {
                                "history"
                            }
                            .into(),
                            invocation: nanika_protocol::ActionInvocation::Explicit
                        });
                    }
                    ProviderInput::Rename(title) => {
                        (Some(title), nanika_extension_chat::ProviderPrompt::from(""))
                    }
                    ProviderInput::Prompt(text) => (None, text)
                };
                self._admit(submission_id)?;
                if let Some(title) = title {
                    let request = self._request(submission_id.get())?;
                    self._renames.insert(request);
                    self.commands.push_back(SessionCommand::Rename {
                        submission: request,
                        title: title.to_owned()
                    });
                    self.revision += 1;
                    return Ok(());
                }
                let request = self._request(submission_id.get())?;
                self._prompts.insert(request);
                self._push(ConversationMessageRole::User, &text.text());
                self.commands.push_back(SessionCommand::Prompt {
                    submission: request,
                    text
                });
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "stop" => {
                self._admit(submission_id)?;
                self.commands.push_back(SessionCommand::Stop);
                for permission in self._permissions.drain(..) {
                    permission.cancel();
                }
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "providers" => {
                self._admit(submission_id)?;
                self.switch_provider = true;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "recover" => {
                self._admit(submission_id)?;
                self.retry_connection = true;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "use-default-directory" => {
                self._admit(submission_id)?;
                self.use_default_directory = true;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "new" => {
                self._admit(submission_id)?;
                self.commands.push_back(SessionCommand::New {
                    directory: self.context.directory.clone().unwrap_or_default()
                });
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "history" => {
                self._admit(submission_id)?;
                self._history_open = true;
                // Keep the last successful inventory visible while refreshing native history.
                // `loaded` describes available data, not freshness.
                self._request_history(None);
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "retry-state" => {
                self._admit(submission_id)?;
                self.retry_state = true;
                self.state_pending();
            }
            ConversationEvent::OptionSelected {
                submission_id,
                control_id,
                value,
                ..
            } if control_id == "model" => {
                self._admit(submission_id)?;
                let (config, value) = self._models.choose(&value)?;
                self.commands
                    .push_back(SessionCommand::SetModel { config, value });
            }
            ConversationEvent::PermissionSelected {
                request_id,
                option_id,
                ..
            } => {
                let index = self
                    ._permissions
                    .iter()
                    .position(|permission| permission.publication.id == request_id)
                    .ok_or("permission is no longer pending")?;
                self._permissions
                    .remove(index)
                    .select(&option_id)
                    .map_err(|error| error.to_string())?;
            }
            _ => return Err("unsupported conversation input".into())
        }
        self.revision += 1;
        Ok(())
    }

    pub(crate) fn receive(&mut self, event: SessionEvent) {
        // Replay is staged until Loaded commits it. It has no visible publication yet.
        let replay = matches!(
            &event,
            SessionEvent::Message { session, .. } | SessionEvent::TurnTiming { session, .. }
                if self._loading_session.as_deref() == Some(session.as_str())
        );
        if !replay {
            self.revision += 1;
        }
        let error = match &event {
            SessionEvent::Failed { error, .. } | SessionEvent::CreationIncomplete { error, .. } => {
                Some(error.clone())
            }
            SessionEvent::Finished {
                result: Err(error), ..
            }
            | SessionEvent::Steered {
                result: Err(error), ..
            }
            | SessionEvent::Loaded {
                result: Err(error), ..
            }
            | SessionEvent::Renamed {
                result: Err(error), ..
            }
            | SessionEvent::Account(Err(error)) => Some(error.to_string()),
            SessionEvent::Rejected { reason, .. } => Some((*reason).into()),
            _ => None
        };
        if let Some(error) = error {
            self._record_error(&error);
        }
        match event {
            SessionEvent::Permission {
                description_key,
                labels,
                native_id,
                request,
                responder
            } => {
                if self._session.as_deref() != Some(request.session_id.to_string().as_str())
                    || self._permissions.len() >= 8
                    || self._prompts.is_empty()
                {
                    let _ = responder.respond_with_error(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "Invalid permission request"
                    ));
                } else {
                    let id = format!("permission-{}", self._next_permission);
                    self._next_permission += 1;
                    if let Some(permission) = crate::chat_permission::ChatPermission::new(
                        id,
                        native_id,
                        *request,
                        responder,
                        description_key,
                        labels
                    ) {
                        self._permissions.push(permission);
                    }
                }
            }
            SessionEvent::PermissionResolved { native_id } => {
                self._permissions
                    .retain(|permission| !permission.belongs_to(&native_id));
            }
            SessionEvent::History(result) => {
                self._history.loading = false;
                if self._history.requested_query != self._history.query {
                    if self._history_open {
                        self._request_history(None);
                    }
                    return;
                }
                self._history.searching = false;
                match result {
                    Ok(page)
                        if page.sessions.len() <= 256
                            && (if self._history.requested_cursor.is_none() {
                                0
                            } else {
                                self._history.entries.len()
                            }) + page.sessions.len()
                                <= 4096 =>
                    {
                        if self._history.requested_cursor.is_none() {
                            self._history.entries.clear();
                            self._history.cursors.clear();
                            self._history.collection += 1;
                            self._history.selected = 0;
                            self._history.offset = 0;
                        }
                        if page
                            .next_cursor
                            .as_ref()
                            .is_some_and(|cursor| !self._history.cursors.insert(cursor.clone()))
                        {
                            self._history.error =
                                Some("Native history cursor did not advance.".into());
                        } else {
                            if page.sessions.is_empty() {
                                self._history.collection += 1;
                            }
                            for entry in page.sessions {
                                if !self
                                    ._history
                                    .entries
                                    .iter()
                                    .any(|old| old.session_id == entry.session_id)
                                {
                                    self._history.entries.push(entry);
                                }
                            }
                            self._history.loaded = true;
                            self._history.cursor = page.next_cursor;
                            self._history.error = None;
                            if self._history.query.trim().is_empty() {
                                // One bounded in-memory inventory survives filtered result replacement.
                                self._history.unfiltered = Some(self._history.entries.clone());
                            }
                        }
                    }
                    Ok(_) => {
                        self._history.error = Some(
                            "History display limit reached. Narrow the CLI search to continue."
                                .into()
                        )
                    }
                    Err(error) => {
                        self._history.error = Some(error.to_string().chars().take(512).collect())
                    }
                }
            }
            SessionEvent::Loading { session } => {
                self._loading_session = Some(session);
                self._loading_messages.clear();
                self._loading_positions.clear();
            }
            SessionEvent::Loaded {
                session,
                result,
                metadata,
                directory
            } => {
                if result.is_ok() && self._loading_session.as_deref() == Some(&session) {
                    self._connecting = false;
                    self.context.directory = Some(directory);
                    self.context.policy = metadata;
                    self._models.replace(
                        result
                            .as_ref()
                            .ok()
                            .and_then(|response| response.model_config.as_ref())
                    );
                    self.context.set_model(
                        result
                            .as_ref()
                            .ok()
                            .and_then(|response| response.model_config.as_ref())
                    );
                    self._modes.replace(
                        result
                            .as_ref()
                            .ok()
                            .and_then(|response| response.modes.clone())
                    );
                    if !self._disconnected {
                        self._error = None;
                    }
                    // Initial restore has no previously admitted native session. Keep
                    // the mounted input authority so typing during connection does not vanish.
                    let same_session = self._session.is_none()
                        || self._session.as_deref() == Some(session.as_str());
                    self._session = Some(session);
                    self._transcript_revision += 1;
                    self._transcript_epoch += 1;
                    let mut messages = std::mem::take(&mut self._loading_messages);
                    let mut positions = std::mem::take(&mut self._loading_positions);
                    if same_session {
                        for mut pending in std::mem::take(&mut self._messages) {
                            if pending.source_id.is_none() {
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
                    self._title = self._loading_title.clone();
                    if same_session {
                        if self._prompts.is_empty()
                            && self._renames.is_empty()
                            && let Some(operation) = &mut self._operation
                        {
                            operation.state = ConversationOperationState::Completed {};
                        }
                    } else {
                        self._rebind();
                    }
                } else if let Err(error) = result {
                    self._connecting = false;
                    let error: String = error.to_string().chars().take(512).collect();
                    self._error = Some(error.clone());
                    if let Some(operation) = &mut self._operation {
                        operation.state = ConversationOperationState::Failed {
                            message: error.into()
                        };
                    }
                }
                self._loading_session = None;
                self._loading_messages.clear();
                self._loading_positions.clear();
            }
            SessionEvent::TurnTiming {
                session,
                turn_id,
                duration_ms
            } => {
                let replay = self._loading_session.as_deref() == Some(session.as_str());
                if !replay && self._session.as_deref() != Some(session.as_str()) {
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
                    if message.details.turn_id.as_deref() == Some(turn_id.as_str()) {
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
            SessionEvent::Message {
                session,
                message,
                append
            } => {
                let replay = self._loading_session.as_deref() == Some(session.as_str());
                if !replay && self._session.as_deref() != Some(session.as_str()) {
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
                            && (old.text.is_empty()
                                || message.role == ConversationMessageRole::User)
                    })
                });
                if let Some(index) = existing {
                    if !replay {
                        self._changes.remove(&(messages[index].changed, index));
                    }
                    messages[index].replace_native(&message, revision, append);
                    if !replay {
                        self._changes.insert((revision, index));
                    }
                    positions.insert(message.id.clone(), index);
                } else {
                    let mut value = ChatMessage::new(self._next_message, message.role, "");
                    self._next_message += 1;
                    value.replace_native(&message, revision, append);
                    positions.insert(message.id.clone(), messages.len());
                    if !replay {
                        self._changes.insert((revision, messages.len()));
                    }
                    messages.push_back(value);
                }
            }
            SessionEvent::DraftConfigured { config } => {
                if self._session.is_none() {
                    self._models.replace(config.as_ref());
                    self.context.set_model(config.as_ref());
                    if let Some(operation) = &mut self._operation {
                        operation.state = ConversationOperationState::Completed {};
                    }
                }
            }
            SessionEvent::Configured {
                session,
                config,
                modes,
                metadata,
                pending
            } => {
                if self._session.as_deref() != Some(session.as_str()) {
                    return;
                }
                self._error = None;
                self.context.set_model(config.as_ref());
                self.context.policy = metadata;
                self._models.replace(config.as_ref());
                self._modes.replace(Some(modes));
                self._modes.pending = pending;
                if self._prompts.is_empty()
                    && let Some(operation) = &mut self._operation
                {
                    operation.state = ConversationOperationState::Completed {};
                }
            }
            SessionEvent::Account(result) => {
                self.context.account = Some(result.map_err(|error| error.to_string()));
            }
            SessionEvent::Resumable { .. } => {}
            SessionEvent::Draft { directory, reset } => {
                self._connecting = false;
                self._session = None;
                self._loading_session = None;
                self._loading_messages.clear();
                self._loading_positions.clear();
                if reset {
                    self._messages.clear();
                    self._positions.clear();
                    self._changes.clear();
                    self._title = self.provider.name().into();
                    self._rebind();
                }
                self._models.replace(None);
                self.context.set_model(None);
                self.context.policy.clear();
                self.context.directory = Some(directory);
                self._disconnected = false;
                self._error = None;
            }
            SessionEvent::Created(session, directory, metadata) => {
                self._connecting = false;
                self.context.directory = Some(directory);
                self.context.policy = metadata;
                self._loading_session = None;
                self._loading_messages.clear();
                self._loading_positions.clear();
                self.context.set_model(session.model_config.as_ref());
                self._models.replace(session.model_config.as_ref());
                self._modes.replace(session.modes.clone());
                if self._session.is_some() {
                    self._messages.clear();
                    self._positions.clear();
                    self._changes.clear();
                    self._title = self.provider.name().into();
                    self._rebind();
                }
                if !self._disconnected {
                    self._error = None;
                }
                self._session = Some(session.session_id.to_string());
            }
            SessionEvent::CreationIncomplete { error, .. } => {
                self.failed(&error);
            }
            SessionEvent::Renamed {
                submission,
                title,
                result
            } => {
                self._renames.remove(&submission);
                let submission = self._finish_request(submission);
                if result.is_ok() {
                    self._title = title;
                }
                if let Some(operation) = &mut self._operation
                    && Some(operation.submission_id.get()) == submission
                {
                    operation.state = match result {
                        Ok(()) => ConversationOperationState::Completed {},
                        Err(error) => ConversationOperationState::Failed {
                            message: error
                                .to_string()
                                .chars()
                                .take(512)
                                .collect::<String>()
                                .into()
                        }
                    };
                }
            }
            SessionEvent::Failed { operation, error } => {
                self._connecting = false;
                if operation == "restore" {
                    self._loading_session = None;
                    self._loading_messages.clear();
                    self._loading_positions.clear();
                }
                if let Some(operation) = &mut self._operation {
                    operation.state = ConversationOperationState::Failed {
                        message: error.chars().take(512).collect::<String>().into()
                    };
                }
            }
            SessionEvent::Title { session, title } => {
                let title: String = title
                    .unwrap_or_default()
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(256)
                    .collect();
                let title = if title.trim().is_empty() {
                    self.provider.name().to_owned()
                } else {
                    title
                };
                if self._loading_session.as_deref() == Some(session.as_str()) {
                    self._loading_title = title;
                } else if self._session.as_deref() == Some(session.as_str()) {
                    self._title = title;
                }
            }
            SessionEvent::Finished { submission, result } => {
                self._prompts.remove(&submission);
                let submission = self._finish_request(submission);
                // The native terminal result supersedes a failed cancellation attempt.
                self._error = result
                    .as_ref()
                    .err()
                    .map(|error| error.to_string().chars().take(512).collect());
                if result.as_ref().is_ok_and(|response| {
                    *response == nanika_extension_chat::ProviderTurnOutcome::Cancelled
                }) {
                    // Cancellation can omit final tool updates. Keep the native status, but do not
                    // present an interrupted turn's unfinished tools as still executing.
                    self._transcript_revision += 1;
                    for (index, message) in self._messages.iter_mut().enumerate() {
                        if let Some(tool) = &mut message.tool {
                            self._changes.remove(&(message.changed, index));
                            tool.interrupted = true;
                            message.changed = self._transcript_revision;
                            self._changes.insert((message.changed, index));
                        }
                    }
                }
                for permission in self._permissions.drain(..) {
                    permission.cancel();
                }
                if let Some(operation) = &mut self._operation
                    && Some(operation.submission_id.get()) == submission
                {
                    operation.state = match result {
                        Ok(_) => ConversationOperationState::Completed {},
                        Err(error) => ConversationOperationState::Failed {
                            message: error
                                .to_string()
                                .chars()
                                .take(512)
                                .collect::<String>()
                                .into()
                        }
                    };
                }
            }
            SessionEvent::Steered { submission, result } => {
                self._prompts.remove(&submission);
                let submission = self._finish_request(submission);
                if let Some(operation) = &mut self._operation
                    && Some(operation.submission_id.get()) == submission
                {
                    operation.state = match result {
                        Ok(()) => ConversationOperationState::Completed {},
                        Err(error) => ConversationOperationState::Failed {
                            message: error
                                .to_string()
                                .chars()
                                .take(512)
                                .collect::<String>()
                                .into()
                        }
                    };
                }
            }
            SessionEvent::Rejected { submission, reason } => {
                self._prompts.remove(&submission);
                let submission = self._finish_request(submission);
                self._error = Some(reason.into());
                if let Some(operation) = &mut self._operation
                    && Some(operation.submission_id.get()) == submission
                {
                    operation.state = ConversationOperationState::Failed {
                        message: reason.into()
                    };
                }
            }
        }
    }

    pub(crate) fn disconnected(&mut self, error: &str) {
        self._disconnected = true;
        // Unsent effects failed with this transport. Never replay them on a later reconnect.
        self.commands.clear();
        self.failed(error);
    }

    pub(crate) fn discovering(&mut self) {
        self._connecting = true;
        self._disconnected = false;
        self._error = None;
        self.revision += 1;
    }

    pub(crate) fn reconnecting(&mut self) {
        self._connecting = true;
        self._needs_directory = false;
        self._disconnected = false;
        self.context.account = None;
        self.state_pending();
    }

    pub(crate) fn reconnect_failed(&mut self, message: nanika_protocol::LocalizedText) {
        self._connecting = false;
        if let nanika_protocol::LocalizedText::Literal(error) = &message {
            self._record_error(error);
        } else {
            self._push(ConversationMessageRole::System, "");
            self._messages.back_mut().unwrap().severity =
                Some(nanika_protocol::ConversationMessageSeverity::Error);
            self._messages.back_mut().unwrap().label = Some(message.clone());
        }
        if let Some(operation) = &mut self._operation {
            operation.state = ConversationOperationState::Failed { message };
        }
        self.revision += 1;
    }

    pub(crate) fn state_pending(&mut self) {
        self._state_failed = false;
        self._error = None;
        self.revision += 1;
    }

    pub(crate) fn state_failed(&mut self, error: &str) {
        // Selection persistence is independent of native execution and permission ownership.
        self._record_error(error);
        self._error = Some(error.chars().take(512).collect());
        self._state_failed = true;
        self.revision += 1;
    }

    pub(crate) fn failed(&mut self, error: &str) {
        self._prompts.clear();
        self._renames.clear();
        self._requests.clear();
        self._connecting = false;
        if self.context.account.is_none() {
            self.context.account = Some(Ok(nanika_extension_chat::ProviderAccount::Unknown));
        }
        self._record_error(error);
        for permission in self._permissions.drain(..) {
            permission.cancel();
        }
        let error: String = error.chars().take(512).collect();
        self._error = Some(error.clone());
        if let Some(operation) = &mut self._operation {
            operation.state = ConversationOperationState::Failed {
                message: error.into()
            };
        }
        self.revision += 1;
    }

    pub(crate) fn command_failed(&mut self, command: SessionCommand, error: &str) {
        let request = match command {
            SessionCommand::Prompt { submission, .. } => {
                self._prompts.remove(&submission);
                Some(submission)
            }
            SessionCommand::Rename { submission, .. } => {
                self._renames.remove(&submission);
                Some(submission)
            }
            _ => None
        };
        let submission = request.and_then(|request| self._finish_request(request));
        self._record_error(error);
        if let Some(operation) = &mut self._operation
            && Some(operation.submission_id.get()) == submission
        {
            operation.state = ConversationOperationState::Failed {
                message: error.to_owned().into()
            };
        }
        self.revision += 1;
    }

    pub(crate) fn stop_failed(&mut self, error: &str) {
        self._record_error(error);
        // Rejected cancellation does not settle the already accepted native prompt.
        let error: String = error.chars().take(512).collect();
        self._error = Some(error.clone());
        if let Some(operation) = &mut self._operation {
            operation.state = ConversationOperationState::Failed {
                message: error.into()
            };
        }
        self.revision += 1;
    }

    pub(crate) fn transcript_source(&self) -> nanika_protocol::TranscriptSource {
        nanika_protocol::TranscriptSource {
            id: format!("{}-{}", self._binding, self._transcript_epoch),
            revision: self._transcript_revision,
            count: self._messages.len()
        }
    }

    pub(crate) fn read_source(
        &self,
        request: &nanika_protocol::SourceRead
    ) -> Option<nanika_protocol::SourceChunk> {
        use nanika_protocol::{SourceChunk, SourceRead, TranscriptEntry, TranscriptRead};
        let SourceRead::Transcript(read) = request else {
            return None;
        };
        let current = self.transcript_source();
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
                let changed: std::collections::BTreeSet<usize> = if *since == 0 {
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

    pub(crate) fn close_child(&mut self, view_id: &str) {
        match view_id {
            "history" => self._history_open = false,
            "modes" => self._modes_open = false,
            _ => unreachable!()
        }
        // Returning to the retained parent route preserves its input authority.
        self.revision += 1;
    }

    pub(crate) fn child_view(&self) -> Option<&'static str> {
        if self._history_open {
            Some("history")
        } else if self._modes_open {
            Some("modes")
        } else {
            None
        }
    }

    pub(crate) fn view_event(&mut self, event: nanika_protocol::ViewEvent) -> Result<(), String> {
        use nanika_protocol::ViewEvent;
        if matches!(event, ViewEvent::Invalidated | ViewEvent::Resumed) {
            // Each replacement publication advances, even when a coalesced notice
            // arrives after the latest native update was already delivered.
            self.revision += 1;
            return Ok(());
        }
        if self._modes_open {
            if let Some(mode) = self._modes.event(event, self.provider)? {
                self.commands.push_back(SessionCommand::SetMode { mode });
                self._modes_open = false;
            }
            self.revision += 1;
            return Ok(());
        }
        if !self._history_open {
            return match event {
                ViewEvent::Conversation { event } => self.event(event),
                _ => Err("unsupported conversation event".into())
            };
        }
        let View::List { list } = self._history.publication(self.provider) else {
            unreachable!()
        };
        match event {
            ViewEvent::SearchChanged { text, .. } => {
                nanika_protocol::validate_view_search_text(&text)?;
                if self._history.query == text {
                    self.revision += 1;
                    return Ok(());
                }
                self._history.query = text;
                // Cached inventory is immediately usable; its refresh stays silent even
                // while an older filtered request is completing.
                self._history.searching =
                    !self._history.query.trim().is_empty() || !self._history.restore_inventory();
                self._history.selected = 0;
                self._history.offset = 0;
                // Filter the existing rows immediately; CLI search still covers unloaded history.
                // Keep the published result set interactive until the newest query replaces it.
                if !self._history.loading {
                    self._request_history(None);
                }
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } if collection_id == list.collection_id && index < list.total() => {
                self._history.selected = index
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            } if collection_id == list.collection_id
                && (offset < list.total() || (offset == 0 && list.total() == 0)) =>
            {
                self._history.offset = offset;
                self._history.count = count.get() as usize;
                if list.has_more && offset.saturating_add(count.get() as usize) >= list.total() {
                    self._request_history(self._history.cursor.clone());
                }
            }
            ViewEvent::ActionInvoked {
                item_id: Some(item),
                action_id,
                invocation
            } => {
                if !list.item(&item).is_some_and(|item| {
                    item.actions.iter().any(|action| {
                        action.id == action_id && action.allows_invocation(invocation)
                    })
                }) {
                    return Err("history action is unavailable".into());
                }
                match action_id.as_str() {
                    "retry-history" => {
                        self._request_history(self._history.requested_cursor.clone());
                    }
                    "load" => {
                        let index = item
                            .strip_prefix(&format!("session-{}-", self._history.collection))
                            .and_then(|value| value.parse::<usize>().ok())
                            .ok_or("invalid native locator")?;
                        let entry = self
                            ._history
                            .entries
                            .get(index)
                            .ok_or("native locator expired")?;
                        self._loading_title = entry
                            .title
                            .clone()
                            .unwrap_or_else(|| self.provider.name().into())
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(256)
                            .collect();
                        self.commands.push_back(SessionCommand::Load {
                            session: entry.session_id.to_string(),
                            directory: entry.cwd.clone()
                        });
                        self._history.error = None;
                        self._history_open = false;
                    }
                    _ => return Err("history action is unavailable".into())
                }
            }
            _ => return Err("invalid history event".into())
        }
        self.revision += 1;
        Ok(())
    }

    fn _request_history(&mut self, cursor: Option<String>) {
        if self._history.loading {
            return;
        }
        self._history.requested_query = self._history.query.clone();
        self._history.requested_cursor = cursor.clone();
        self.commands.push_back(SessionCommand::History {
            query: self._history.query.clone(),
            cursor
        });
        if self._history.error.take().is_some() {
            self._history.collection += 1;
        }
        self._history.loading = true;
    }

    fn _rebind(&mut self) {
        self._binding_epoch += 1;
        self._binding = format!(
            "{}-conversation-{}-{}",
            self.provider.id(),
            self._owner,
            self._binding_epoch
        );
        self._submission = 0;
        self._operation = None;
    }

    // UI submission sequences restart with a route; native requests outlive that route.
    // Correlate acknowledgements without letting an old completion settle a new input.
    fn _request(&mut self, submission: u32) -> Result<u32, String> {
        let next = self
            ._next_request
            .checked_add(1)
            .ok_or("Conversation request limit reached")?
            .max(submission);
        self._next_request = next;
        self._requests
            .insert(next, (self._binding.clone(), submission));
        Ok(next)
    }

    fn _finish_request(&mut self, request: u32) -> Option<u32> {
        self._requests
            .remove(&request)
            .and_then(|(binding, submission)| (binding == self._binding).then_some(submission))
    }

    fn _admit(&mut self, submission: std::num::NonZeroU32) -> Result<(), String> {
        if submission.get() <= self._submission {
            return Err("stale submission".into());
        }
        self._submission = submission.get();
        self._operation = Some(ConversationOperation {
            submission_id: submission,
            state: ConversationOperationState::Admitted {}
        });
        Ok(())
    }

    fn _record_error(&mut self, error: &str) {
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
        // This is a newly observed failure, not a timestamp inferred for restored history.
        self._messages.back_mut().unwrap().details.timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|elapsed| elapsed.as_secs() as i64);
        self._messages.back_mut().unwrap().explanation = self
            .provider
            .adapter()
            .ok()
            .and_then(|adapter| adapter.explain_error(error));
        self._messages.back_mut().unwrap().severity =
            Some(nanika_protocol::ConversationMessageSeverity::Error);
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
#[path = "../tests/ChatConversation.rs"]
mod tests;

// Retry is an offered recovery action, not a generic decoration for every failure.
fn _retryable_connection_error(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "connection reset",
        "connection refused",
        "connection timed out",
        "network is unreachable",
        "temporary failure in name resolution",
        "http 502",
        "http 503",
        "http 504"
    ]
    .iter()
    .any(|cause| error.contains(cause))
}
