use std::collections::VecDeque;

use nanika_extension_chat::session::{SessionCommand, SessionEvent};
use nanika_extension_chat::{Provider, ProviderCapabilities};
use nanika_protocol::{
    Action, ConversationEvent, ConversationTextInput, ConversationView, View, message
};

use crate::chat_context::ChatContext;
use crate::chat_history::{ChatHistory, HistoryAction};
use crate::chat_models::ChatModels;
use crate::chat_modes::ChatModes;
use crate::chat_permission::ChatPermission;
use crate::conversation_action::ConversationAction;
use crate::submission_tracker::SubmissionTracker;
use crate::transcript_store::TranscriptStore;

pub(crate) struct ChatConversation {
    _provider: Provider,
    _capabilities: ProviderCapabilities,
    pub(crate) connection_changed: bool,
    _needs_directory: bool,
    _disconnected: bool,
    _context: ChatContext,
    pub(crate) open: bool,
    _revision: u64,
    pub(crate) commands: VecDeque<SessionCommand>,
    _state_failed: bool,
    _session: Option<String>,
    _title: String,
    _connecting: bool,
    _history: ChatHistory,
    _history_open: bool,
    _modes: ChatModes,
    _modes_open: bool,
    _models: ChatModels,
    _loading_title: String,
    _error: Option<String>,
    _permissions: Vec<ChatPermission>,
    _next_permission: u64,
    _submissions: SubmissionTracker,
    _transcript: TranscriptStore
}

impl ChatConversation {
    /// Creates a provider-neutral conversation bound to `provider`, `owner`, and declared `capabilities`.
    pub(crate) fn new(provider: Provider, owner: u64, capabilities: ProviderCapabilities) -> Self {
        let name: String = provider.name().into();
        Self {
            _provider: provider,
            _capabilities: capabilities,
            connection_changed: false,
            _needs_directory: false,
            _disconnected: false,
            _context: ChatContext::default(),
            open: true,
            _revision: 1,
            commands: VecDeque::new(),
            _state_failed: false,
            _session: None,
            _title: name.clone(),
            _connecting: true,
            _history: ChatHistory::default(),
            _history_open: false,
            _modes: ChatModes::default(),
            _modes_open: false,
            _models: ChatModels::default(),
            _loading_title: name,
            _error: None,
            _permissions: Vec::new(),
            _next_permission: 1,
            _submissions: SubmissionTracker::new(provider, owner),
            _transcript: TranscriptStore::default()
        }
    }

    pub(crate) fn revision(&self) -> u64 {
        self._revision
    }

    pub(crate) fn set_revision(&mut self, revision: u64) {
        self._revision = revision;
    }

    pub(crate) fn advance_revision(&mut self) {
        self._revision += 1;
    }

    pub(crate) fn context(&self) -> &ChatContext {
        &self._context
    }

    pub(crate) fn context_mut(&mut self) -> &mut ChatContext {
        &mut self._context
    }

    pub(crate) fn native_session(&self) -> Option<&str> {
        self._session.as_deref()
    }

    pub(crate) fn binding(&self) -> &str {
        self._submissions.binding()
    }

    pub(crate) fn last_operation_submission(&self) -> Option<std::num::NonZeroU32> {
        self._submissions.last_submission()
    }

    pub(crate) fn acknowledge_replacement(
        &mut self,
        submission_id: std::num::NonZeroU32,
        previous_binding: String
    ) {
        self._submissions
            .acknowledge_replacement(submission_id, previous_binding);
    }

    pub(crate) fn fresh_draft(&self, directory: std::path::PathBuf, owner: u64) -> Self {
        let mut draft = Self::new(self._provider, owner, self._capabilities);
        draft._context = self._context.clone();
        if directory.as_os_str().is_empty() {
            draft.choose_directory();
        } else {
            draft._context.directory = Some(directory);
        }
        draft._context.policy.clear();
        if self._capabilities.models {
            draft._models = self._models.clone();
        }
        draft._connecting = false;
        draft._revision = self._revision + 1;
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
        self._context.directory = None;
        self._revision += 1;
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self._submissions.has_background_work()
    }

    pub(crate) fn reopen(&mut self) {
        if !self.open {
            // A new host route starts a fresh submission sequence. Retain the native turn and text.
            self._submissions.rebind();
            self.open = true;
            self._revision += 1;
        }
    }

    pub(crate) fn publication_for(&self, view_id: &str) -> View {
        match view_id {
            "history" => self._history.publication(self._provider),
            "modes" => self._modes.publication(self._provider),
            _ => self._conversation_publication()
        }
    }

    /// Navigation belongs to the Chat route, not to an individual native session.
    pub(crate) fn transfer_history(&mut self, target: &mut Self) {
        if self._provider != target._provider {
            return;
        }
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

    pub(crate) fn close_history(&mut self) {
        self._history_open = false;
        self._modes_open = false;
    }

    pub(crate) fn publication(&self) -> View {
        if self._history_open {
            return self._history.publication(self._provider);
        }
        if self._modes_open {
            return self._modes.publication(self._provider);
        }
        self._conversation_publication()
    }

    fn _conversation_publication(&self) -> View {
        let mut send = Action::primary("send", message("conversation-send", []));
        send.icon = Some(nanika_protocol::ActionIcon::ArrowUp);
        send.enabled = true;
        let mut stop = Action::primary("stop", message("conversation-stop", []));
        stop.icon = Some(nanika_protocol::ActionIcon::Square);
        stop.role = Some(nanika_protocol::ActionRole::Stop);
        stop.enabled = self._submissions.has_active_prompts();
        let mut new = Action::primary("new", message("conversation-new", []));
        new.icon = Some(nanika_protocol::ActionIcon::Plus);
        new.enabled = true;
        let providers = Action::primary("providers", message("action-switch-provider", []));

        let mut actions = vec![send, stop];
        if self._capabilities.rename {
            let mut rename = Action::primary("rename", message("conversation-rename", []));
            rename.icon = Some(nanika_protocol::ActionIcon::Pencil);
            rename.enabled = true;
            actions.push(rename);
        }
        actions.push(new);
        if self._capabilities.history {
            let mut history = Action::primary("history", message("action-open-history", []));
            history.icon = Some(nanika_protocol::ActionIcon::History);
            history.enabled = true;
            actions.push(history);
        }
        actions.push(providers);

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
            && !self._submissions.has_active_prompts()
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

        let selects = if self._capabilities.models {
            self._models
                .control(true, self._provider)
                .map(|mut select| {
                    select.summary_index = Some(u8::from(self._context.directory.is_some()));
                    select
                })
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };

        View::Conversation {
            conversation: Box::new(ConversationView {
                selects,
                binding: self._submissions.binding().to_owned(),
                title: self._title.clone().into(),
                setup: (self._needs_directory && !self.connection_changed).then(|| {
                    nanika_protocol::ViewSetup {
                        title: message("setup-directory-title", []),
                        description: message("setup-directory-description", []),
                        primary_action_id: "use-default-directory".into(),
                        secondary_action_ids: if self._capabilities.history {
                            vec!["history".into()]
                        } else {
                            Vec::new()
                        }
                    }
                }),
                summary: Some(self._context.summary(self._provider)),
                metadata: if self._context.directory.is_some() || self._session.is_some() {
                    let mut metadata = self._context.metadata(self._provider);
                    metadata.push(nanika_protocol::ViewMetadata {
                        copyable: None,
                        title: message("context-provider", []),
                        value: self._provider.name().into()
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
                working: self._submissions.has_active_prompts(),
                loading: (self._connecting
                    && self._session.is_none()
                    && !self._needs_directory
                    && !self._disconnected
                    && !self._state_failed
                    && self._error.is_none())
                .then(|| {
                    if self._transcript.is_loading() {
                        message("conversation-restoring", [])
                    } else {
                        message(
                            "conversation-connecting",
                            [("provider".into(), self._provider.name().into())]
                        )
                    }
                }),
                transcript: self.transcript_source(),
                composer: ConversationTextInput {
                    id: "composer".into(),
                    action_id: "send".into(),
                    placeholder: message(
                        "conversation-placeholder",
                        [("provider".into(), self._provider.name().into())]
                    ),
                    completions: self
                        ._provider
                        .adapter()
                        .ok()
                        .map(|adapter| adapter.completions()),
                    max_chars: nanika_protocol::MAX_COMPOSER_CHARS
                },
                rename: self._capabilities.rename.then(|| ConversationTextInput {
                    id: "rename".into(),
                    action_id: "rename".into(),
                    placeholder: message("conversation-rename-placeholder", []),
                    completions: None,
                    max_chars: 256
                }),
                actions,
                disabled_reason: None,
                operation: self._submissions.operation().cloned(),
                permissions: self
                    ._permissions
                    .iter()
                    .map(|permission| permission.publication.clone())
                    .collect()
            })
        }
    }

    pub(crate) fn event(&mut self, event: ConversationEvent) -> Result<ConversationAction, String> {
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
        let mut outbound = ConversationAction::None;
        match event {
            ConversationEvent::TextSubmitted {
                submission_id,
                text,
                control_id,
                ..
            } => {
                use nanika_extension_chat::ProviderInput;
                let input = if control_id == "rename" {
                    if !self._capabilities.rename {
                        return Err("unsupported conversation input".into());
                    }
                    ProviderInput::Rename(text.clone())
                } else {
                    match self
                        ._provider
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
                        Err(error) => return self._reject_input(submission_id, error)
                    }
                };
                let (title, text) = match input {
                    ProviderInput::Permissions => {
                        if !self._capabilities.modes {
                            return self._reject_input(
                                submission_id,
                                "This command is not available through the current CLI connection."
                            );
                        }
                        self._submissions.admit(submission_id)?;
                        self._modes_open = true;
                        self._revision += 1;
                        return Ok(ConversationAction::None);
                    }
                    ProviderInput::New => {
                        return self.event(ConversationEvent::ActionInvoked {
                            binding: conversation.binding.clone(),
                            submission_id,
                            action_id: "new".into(),
                            invocation: nanika_protocol::ActionInvocation::Explicit
                        });
                    }
                    ProviderInput::History => {
                        if !self._capabilities.history {
                            return self._reject_input(
                                submission_id,
                                "This command is not available through the current CLI connection."
                            );
                        }
                        return self.event(ConversationEvent::ActionInvoked {
                            binding: conversation.binding.clone(),
                            submission_id,
                            action_id: "history".into(),
                            invocation: nanika_protocol::ActionInvocation::Explicit
                        });
                    }
                    ProviderInput::Rename(title) => {
                        if !self._capabilities.rename {
                            return self._reject_input(
                                submission_id,
                                "This command is not available through the current CLI connection."
                            );
                        }
                        (Some(title), nanika_extension_chat::ProviderPrompt::from(""))
                    }
                    ProviderInput::Prompt(text) => (None, text)
                };
                self._submissions.admit(submission_id)?;
                if let Some(title) = title {
                    let request = self._submissions.start_rename(submission_id)?;
                    self.commands.push_back(SessionCommand::Rename {
                        submission: request,
                        title: title.to_owned()
                    });
                    self._revision += 1;
                    return Ok(ConversationAction::None);
                }
                let request = self._submissions.start_prompt(submission_id)?;
                self._transcript.push_user(&text.text());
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
                self._submissions.admit(submission_id)?;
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
                self._submissions.admit(submission_id)?;
                outbound = ConversationAction::SwitchProvider;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "recover" => {
                self._submissions.admit(submission_id)?;
                outbound = ConversationAction::RetryConnection;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "use-default-directory" => {
                self._submissions.admit(submission_id)?;
                outbound = ConversationAction::UseDefaultDirectory;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "new" => {
                self._submissions.admit(submission_id)?;
                self.commands.push_back(SessionCommand::New {
                    directory: self._context.directory.clone().unwrap_or_default()
                });
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "history" => {
                self._submissions.admit(submission_id)?;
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
                self._submissions.admit(submission_id)?;
                self.state_pending();
                return Ok(ConversationAction::RetryState);
            }
            ConversationEvent::OptionSelected {
                submission_id,
                control_id,
                value,
                ..
            } if control_id == "model" => {
                self._submissions.admit(submission_id)?;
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
        self._revision += 1;
        Ok(outbound)
    }

    pub(crate) fn receive(&mut self, event: SessionEvent) {
        // Replay is staged until Loaded commits it. It has no visible publication yet.
        let replay = matches!(
            &event,
            SessionEvent::Message { session, .. } | SessionEvent::TurnTiming { session, .. }
                if self._transcript.is_loading_session(session)
        );
        if !replay {
            self._revision += 1;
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
                    || !self._submissions.has_active_prompts()
                {
                    let _ = responder.respond_with_error(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "Invalid permission request"
                    ));
                } else {
                    let id = format!("permission-{}", self._next_permission);
                    self._next_permission += 1;
                    if let Some(permission) = ChatPermission::new(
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
                if let HistoryAction::Request { query, cursor } =
                    self._history.apply_page(result, self._history_open)
                {
                    self.commands
                        .push_back(SessionCommand::History { query, cursor });
                }
            }
            SessionEvent::Loading { session } => {
                self._transcript.begin_loading(session);
            }
            SessionEvent::Loaded {
                session,
                result,
                metadata,
                directory
            } => {
                if result.is_ok() && self._transcript.is_loading_session(&session) {
                    self._connecting = false;
                    self._context.directory = Some(directory);
                    self._context.policy = metadata;
                    let model_config = result
                        .as_ref()
                        .ok()
                        .and_then(|response| response.model_config.as_ref());
                    let modes = result
                        .as_ref()
                        .ok()
                        .and_then(|response| response.modes.clone());
                    self._models.replace(model_config);
                    self._context.set_model(model_config);
                    self._modes.replace(modes);
                    if !self._disconnected {
                        self._error = None;
                    }
                    // Initial restore has no previously admitted native session. Keep
                    // the mounted input authority so typing during connection does not vanish.
                    let same_session = self._session.is_none()
                        || self._session.as_deref() == Some(session.as_str());
                    self._session = Some(session);
                    self._transcript.commit_loaded(same_session);
                    self._title = self._loading_title.clone();
                    if same_session {
                        self._submissions.complete_if_idle();
                    } else {
                        self._submissions.rebind();
                    }
                } else if let Err(error) = result {
                    self._connecting = false;
                    let error: String = error.to_string().chars().take(512).collect();
                    self._error = Some(error.clone());
                    self._submissions.fail_operation(error);
                }
                self._transcript.clear_loading();
            }
            SessionEvent::TurnTiming {
                session,
                turn_id,
                duration_ms
            } => {
                self._transcript.apply_turn_timing(
                    &session,
                    self._session.as_deref(),
                    &turn_id,
                    duration_ms
                );
            }
            SessionEvent::Message {
                session,
                message,
                append
            } => {
                self._transcript.apply_message(
                    &session,
                    self._session.as_deref(),
                    &message,
                    append
                );
            }
            SessionEvent::DraftConfigured { config } => {
                if self._session.is_none() {
                    self._models.replace(config.as_ref());
                    self._context.set_model(config.as_ref());
                    self._submissions.complete_all();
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
                self._context.set_model(config.as_ref());
                self._context.policy = metadata;
                self._models.replace(config.as_ref());
                self._modes.replace(Some(modes));
                self._modes.pending = pending;
                if !self._submissions.has_active_prompts() {
                    self._submissions.complete_all();
                }
            }
            SessionEvent::Account(result) => {
                self._context.account = Some(result.map_err(|error| error.to_string()));
            }
            SessionEvent::Resumable { .. } => {}
            SessionEvent::Draft { directory, reset } => {
                self._connecting = false;
                self._session = None;
                self._transcript.clear_loading();
                if reset {
                    self._transcript.clear_all();
                    self._title = self._provider.name().into();
                    self._submissions.rebind();
                }
                self._models.replace(None);
                self._context.set_model(None);
                self._context.policy.clear();
                self._context.directory = Some(directory);
                self._disconnected = false;
                self._error = None;
            }
            SessionEvent::Created(session, directory, metadata) => {
                self._connecting = false;
                self._context.directory = Some(directory);
                self._context.policy = metadata;
                self._transcript.clear_loading();
                self._context.set_model(session.model_config.as_ref());
                self._models.replace(session.model_config.as_ref());
                self._modes.replace(session.modes.clone());
                if self._session.is_some() {
                    self._transcript.clear_all();
                    self._title = self._provider.name().into();
                    self._submissions.rebind();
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
                if result.is_ok() {
                    self._title = title;
                }
                let text_result = result
                    .as_ref()
                    .map(|_| ())
                    .map_err(std::io::Error::to_string);
                self._submissions.complete_rename(
                    submission,
                    match &text_result {
                        Ok(()) => Ok(()),
                        Err(error) => Err(error.as_str())
                    }
                );
            }
            SessionEvent::Failed { operation, error } => {
                self._connecting = false;
                if operation == "restore" {
                    self._transcript.clear_loading();
                }
                self._submissions
                    .fail_operation(error.chars().take(512).collect::<String>());
            }
            SessionEvent::Title { session, title } => {
                let title: String = title
                    .unwrap_or_default()
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(256)
                    .collect();
                let title = if title.trim().is_empty() {
                    self._provider.name().to_owned()
                } else {
                    title
                };
                if self._transcript.is_loading_session(&session) {
                    self._loading_title = title;
                } else if self._session.as_deref() == Some(session.as_str()) {
                    self._title = title;
                }
            }
            SessionEvent::Finished { submission, result } => {
                // The native terminal result supersedes a failed cancellation attempt.
                self._error = result
                    .as_ref()
                    .err()
                    .map(|error| error.to_string().chars().take(512).collect());
                if result.as_ref().is_ok_and(|response| {
                    *response == nanika_extension_chat::ProviderTurnOutcome::Cancelled
                }) {
                    self._transcript.mark_tools_interrupted();
                }
                for permission in self._permissions.drain(..) {
                    permission.cancel();
                }
                let text_result = result
                    .as_ref()
                    .map(|_| ())
                    .map_err(std::io::Error::to_string);
                self._submissions.complete_prompt(
                    submission,
                    match &text_result {
                        Ok(()) => Ok(()),
                        Err(error) => Err(error.as_str())
                    }
                );
            }
            SessionEvent::Steered { submission, result } => {
                let text_result = result
                    .as_ref()
                    .map(|_| ())
                    .map_err(std::io::Error::to_string);
                self._submissions.complete_prompt(
                    submission,
                    match &text_result {
                        Ok(()) => Ok(()),
                        Err(error) => Err(error.as_str())
                    }
                );
            }
            SessionEvent::Rejected { submission, reason } => {
                self._error = Some(reason.into());
                self._submissions.complete_prompt(submission, Err(reason));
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
        self._revision += 1;
    }

    pub(crate) fn reconnecting(&mut self) {
        self._connecting = true;
        self._needs_directory = false;
        self._disconnected = false;
        self._context.account = None;
        self.state_pending();
    }

    pub(crate) fn reconnect_failed(&mut self, message: nanika_protocol::LocalizedText) {
        self._connecting = false;
        if let nanika_protocol::LocalizedText::Literal(error) = &message {
            self._record_error(error);
        } else {
            self._transcript.push_localized_error(message.clone());
        }
        self._submissions.fail_operation(message);
        self._revision += 1;
    }

    pub(crate) fn state_pending(&mut self) {
        self._state_failed = false;
        self._error = None;
        self._revision += 1;
    }

    pub(crate) fn state_failed(&mut self, error: &str) {
        // Selection persistence is independent of native execution and permission ownership.
        self._record_error(error);
        self._error = Some(error.chars().take(512).collect());
        self._state_failed = true;
        self._revision += 1;
    }

    pub(crate) fn failed(&mut self, error: &str) {
        self._submissions.clear_for_failure();
        self._connecting = false;
        if self._context.account.is_none() {
            self._context.account = Some(Ok(nanika_extension_chat::ProviderAccount::Unknown));
        }
        self._record_error(error);
        for permission in self._permissions.drain(..) {
            permission.cancel();
        }
        let error: String = error.chars().take(512).collect();
        self._error = Some(error.clone());
        self._submissions.fail_operation(error);
        self._revision += 1;
    }

    pub(crate) fn command_failed(&mut self, command: SessionCommand, error: &str) {
        self._record_error(error);
        match command {
            SessionCommand::Prompt { submission, .. } => {
                self._submissions.complete_prompt(submission, Err(error));
            }
            SessionCommand::Rename { submission, .. } => {
                self._submissions.complete_rename(submission, Err(error));
            }
            _ => {}
        }
        self._revision += 1;
    }

    pub(crate) fn stop_failed(&mut self, error: &str) {
        self._record_error(error);
        // Rejected cancellation does not settle the already accepted native prompt.
        let error: String = error.chars().take(512).collect();
        self._error = Some(error.clone());
        self._submissions.fail_operation(error);
        self._revision += 1;
    }

    pub(crate) fn transcript_source(&self) -> nanika_protocol::TranscriptSource {
        self._transcript.source(self._submissions.binding())
    }

    pub(crate) fn read_source(
        &self,
        request: &nanika_protocol::SourceRead
    ) -> Option<nanika_protocol::SourceChunk> {
        self._transcript
            .read_source(self._submissions.binding(), request)
    }

    pub(crate) fn close_child(&mut self, view_id: &str) {
        match view_id {
            "history" => self._history_open = false,
            "modes" => self._modes_open = false,
            _ => unreachable!()
        }
        // Returning to the retained parent route preserves its input authority.
        self._revision += 1;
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

    pub(crate) fn view_event(
        &mut self,
        event: nanika_protocol::ViewEvent
    ) -> Result<ConversationAction, String> {
        use nanika_protocol::ViewEvent;
        if matches!(event, ViewEvent::Invalidated | ViewEvent::Resumed) {
            // Each replacement publication advances, even when a coalesced notice
            // arrives after the latest native update was already delivered.
            self._revision += 1;
            return Ok(ConversationAction::None);
        }
        if self._modes_open {
            if let Some(mode) = self._modes.event(event, self._provider)? {
                self.commands.push_back(SessionCommand::SetMode { mode });
                self._modes_open = false;
            }
            self._revision += 1;
            return Ok(ConversationAction::None);
        }
        if !self._history_open {
            return match event {
                ViewEvent::Conversation { event } => self.event(event),
                _ => Err("unsupported conversation event".into())
            };
        }
        let action = self._history.event(event, self._provider)?;
        match action {
            HistoryAction::None => {}
            HistoryAction::Request { query, cursor } => {
                self.commands
                    .push_back(SessionCommand::History { query, cursor });
            }
            HistoryAction::Load {
                session,
                directory,
                title
            } => {
                self._loading_title = title;
                self.commands
                    .push_back(SessionCommand::Load { session, directory });
                self._history_open = false;
            }
        }
        self._revision += 1;
        Ok(ConversationAction::None)
    }

    fn _request_history(&mut self, cursor: Option<String>) {
        if let HistoryAction::Request { query, cursor } = self._history.start_request(cursor) {
            self.commands
                .push_back(SessionCommand::History { query, cursor });
        }
    }

    fn _reject_input(
        &mut self,
        submission_id: std::num::NonZeroU32,
        error: impl Into<String>
    ) -> Result<ConversationAction, String> {
        // Surface provider command/argument rejections explicitly in the
        // conversation stream and preserve the user's draft for correction.
        let error = error.into();
        self._submissions.admit(submission_id)?;
        self._record_error(&error);
        self._submissions.fail_operation(error);
        self._revision += 1;
        Ok(ConversationAction::None)
    }

    fn _record_error(&mut self, error: &str) {
        let explanation = self
            ._provider
            .adapter()
            .ok()
            .and_then(|adapter| adapter.explain_error(error));
        self._transcript.record_error(error, explanation);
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
