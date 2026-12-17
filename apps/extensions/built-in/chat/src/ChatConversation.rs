use std::collections::VecDeque;

use nanika_extension_chat::session::{SessionCommand, SessionEvent};
use nanika_extension_chat::{Provider, ProviderCapabilities};
use nanika_protocol::{
    Action, ConversationEvent, ConversationTextInput, ConversationView, View, message
};

use crate::chat_context::ChatContext;
use crate::chat_controls::ChatControls;
use crate::chat_history::{ChatHistory, HistoryAction};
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
    _setup_history_prefetched: bool,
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
    _controls: ChatControls,
    _loading_title: String,
    _error: Option<String>,
    _native_commands: Vec<String>,
    _cached_completions: Vec<String>,
    _permissions: Vec<ChatPermission>,
    _next_permission: u64,
    _submissions: SubmissionTracker,
    _transcript: TranscriptStore
}

impl ChatConversation {
    /// Creates a provider-neutral conversation bound to `provider`, `owner`, and declared `capabilities`.
    pub(crate) fn new(provider: Provider, owner: u64, capabilities: ProviderCapabilities) -> Self {
        let name: String = provider.name().into();
        let cached_completions = Self::_build_completions(provider, &[]);
        Self {
            _provider: provider,
            _capabilities: capabilities,
            connection_changed: false,
            _needs_directory: false,
            _setup_history_prefetched: false,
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
            _controls: ChatControls::default(),
            _loading_title: name,
            _error: None,
            _native_commands: Vec::new(),
            _cached_completions: cached_completions,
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
            draft._controls = self._controls.clone();
        }
        draft._native_commands = self._native_commands.clone();
        draft._cached_completions = self._cached_completions.clone();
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
        if !self._history.loading {
            self._setup_history_prefetched = false;
        }
        self._disconnected = false;
        self._error = None;
        self._context.directory = None;
        self._revision += 1;
    }

    pub(crate) fn seed_recent_history(
        &mut self,
        entries: Vec<nanika_extension_chat::ProviderHistoryEntry>
    ) {
        self._history.seed_recent(entries);
    }

    pub(crate) fn recent_history_snapshot(
        &self
    ) -> Option<Vec<nanika_extension_chat::ProviderHistoryEntry>> {
        self._history.unfiltered_snapshot(16)
    }

    pub(crate) fn reset_setup_history_prefetch(&mut self) {
        self._setup_history_prefetched = false;
    }

    /// Starts at most one background refresh while Setup is shown. Returns the command and
    /// whether the UI should reveal the inline loading placeholder (when no cached items exist).
    pub(crate) fn take_setup_history_prefetch(&mut self) -> Option<(SessionCommand, bool)> {
        if !self._needs_directory
            || !self._capabilities.history
            || self._setup_history_prefetched
            || self._history.loading
        {
            return None;
        }
        let shows_loading = self
            ._history
            .recent_setup_items(self._provider, nanika_protocol::MAX_SETUP_RECENT_ITEMS)
            .is_empty();
        self._setup_history_prefetched = true;
        match self._history.start_unfiltered_request() {
            HistoryAction::Request { query, cursor } => {
                if shows_loading {
                    self._revision += 1;
                }
                Some((SessionCommand::History { query, cursor }, shows_loading))
            }
            HistoryAction::None | HistoryAction::Load { .. } => None
        }
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self._submissions.has_background_work()
    }

    pub(crate) fn active_prompt_count(&self) -> usize {
        self._submissions.active_prompt_count()
    }

    /// Returns whether the underlying provider worker currently owns an in-flight
    /// prompt or rename, excluding commands still queued locally for delivery.
    pub(crate) fn has_worker_in_flight_work(&self) -> bool {
        let queued_prompts = self
            .commands
            .iter()
            .filter(|command| matches!(command, SessionCommand::Prompt { .. }))
            .count();
        let queued_renames = self
            .commands
            .iter()
            .filter(|command| matches!(command, SessionCommand::Rename { .. }))
            .count();
        self._submissions.active_prompt_count() > queued_prompts
            || self._submissions.active_rename_count() > queued_renames
    }

    pub(crate) fn reopen(&mut self) {
        if !self.open {
            // A new host route starts a fresh submission sequence. Retain the native turn and text.
            self._submissions.rebind();
            self.open = true;
            if self._needs_directory {
                self._setup_history_prefetched = false;
            }
            self._revision += 1;
        }
    }

    pub(crate) fn publication_for(&self, view_id: &str) -> View {
        match view_id {
            "history" => self._history.publication(self._provider),
            "modes" => self._modes.publication(),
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
        std::mem::swap(
            &mut self._setup_history_prefetched,
            &mut target._setup_history_prefetched
        );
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
            return self._modes.publication();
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
        let mut providers = Action::primary("providers", message("action-switch-provider", []));
        providers.icon = Some(nanika_protocol::ActionIcon::ArrowLeftRight);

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

        let mut setup_recent_items = Vec::new();
        if self._needs_directory {
            actions.push(Action::primary(
                "use-default-directory",
                message("conversation-new", [])
            ));
            if self._capabilities.history {
                for (action_id, title) in self
                    ._history
                    .recent_setup_items(self._provider, nanika_protocol::MAX_SETUP_RECENT_ITEMS)
                {
                    actions.push(Action::primary(
                        action_id.clone(),
                        message("history-load", [])
                    ));
                    setup_recent_items.push(nanika_protocol::ViewSetupItem {
                        action_id,
                        title: title.into()
                    });
                }
            }
        }
        if (self.connection_changed
            || self
                ._error
                .as_deref()
                .is_some_and(|error| self._provider.adapter().is_retryable_error(error)))
            && !self._needs_directory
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

        let mut selects = if self._capabilities.models {
            self._controls
                .controls(true, self._provider, self._context.directory.is_some())
        } else {
            Vec::new()
        };
        if self._capabilities.modes
            && let Some(mode_select) = self._modes.control(true)
        {
            selects.push(mode_select);
        }

        View::Conversation {
            conversation: Box::new(ConversationView {
                selects,
                binding: self._submissions.binding().to_owned(),
                title: self._title.clone().into(),
                icon: Some(nanika_protocol::ViewItemIcon::Package {
                    path: format!("assets/providers/{}.png", self._provider.id())
                }),
                setup: self._needs_directory.then(|| nanika_protocol::ViewSetup {
                    title: message("setup-directory-title", []),
                    primary_action_id: "use-default-directory".into(),
                    secondary_action_ids: if self._capabilities.history {
                        vec!["history".into()]
                    } else {
                        Vec::new()
                    },
                    recent_loading: (self._capabilities.history
                        && setup_recent_items.is_empty()
                        && self._history.loading)
                        .then(|| message("setup-recent-title", [])),
                    recent_section: (!setup_recent_items.is_empty()).then(|| {
                        nanika_protocol::ViewSetupSection {
                            title: message("setup-recent-title", []),
                            items: setup_recent_items
                        }
                    })
                }),
                summary: Some(self._context.summary(self._provider)),
                metadata: if self._context.directory.is_some() || self._session.is_some() {
                    let mut metadata = self._context.metadata(self._provider);
                    metadata.push(nanika_protocol::ViewMetadata {
                        copyable: None,
                        tone: None,
                        title: message("context-provider", []),
                        value: self._provider.name().into()
                    });
                    if let Some(session) = &self._session {
                        metadata.push(nanika_protocol::ViewMetadata {
                            copyable: Some(true),
                            tone: None,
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
                    completions: Some(self._cached_completions.clone()),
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
                    match self._provider.adapter().parse_input(
                        &nanika_extension_chat::ProviderPrompt {
                            parts: parts.unwrap_or_else(|| {
                                vec![nanika_protocol::ConversationPromptPart::Text {
                                    text: text.clone()
                                }]
                            })
                        },
                        &self._native_commands
                    ) {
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
                self._submissions.start_stop(submission_id)?;
                let mut retained = std::collections::VecDeque::with_capacity(self.commands.len());
                for command in self.commands.drain(..) {
                    if let SessionCommand::Prompt { submission, .. } = command {
                        self._submissions.complete_prompt(submission, Ok(()));
                    } else {
                        retained.push_back(command);
                    }
                }
                self.commands = retained;
                if self._submissions.has_active_prompts() {
                    self.commands.push_back(SessionCommand::Stop);
                }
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
            } if self._needs_directory && action_id.starts_with("setup-recent-") => {
                let (session, directory, title) = self
                    ._history
                    .resolve_setup_recent(&action_id, self._provider)?;
                self._submissions.admit(submission_id)?;
                self._loading_title = title;
                self.commands
                    .push_back(SessionCommand::Load { session, directory });
                outbound = ConversationAction::LoadSetupRecent;
            }
            ConversationEvent::ActionInvoked {
                submission_id,
                action_id,
                ..
            } if action_id == "new" => {
                self._submissions.admit(submission_id)?;
                self.commands.push_back(SessionCommand::New);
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
            } => {
                if control_id == "mode" {
                    if !self._capabilities.modes
                        || !self._modes.state.as_ref().is_some_and(|state| {
                            state.available_modes.iter().any(|m| m.id == value)
                        })
                    {
                        return Err("Execution mode is unavailable".into());
                    }
                    self._submissions.admit_config(submission_id)?;
                    self.commands
                        .push_back(SessionCommand::SetMode { mode: value });
                } else {
                    if !self._capabilities.models {
                        return Err("Configuration unavailable".into());
                    }
                    let (config, value) = self._controls.choose(&control_id, &value)?;
                    self._submissions.admit_config(submission_id)?;
                    self.commands
                        .push_back(SessionCommand::SetConfig { config, value });
                }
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
        if let Some(error) = event.error_text() {
            self._record_error(&error);
        }
        match event {
            SessionEvent::Permission {
                description,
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
                    if let Some(permission) =
                        ChatPermission::new(id, native_id, *request, responder, description, labels)
                    {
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
                    let controls = result
                        .as_ref()
                        .ok()
                        .map(|response| response.controls.as_slice())
                        .unwrap_or(&[]);
                    let modes = result
                        .as_ref()
                        .ok()
                        .and_then(|response| response.modes.clone());
                    self._controls.replace(controls);
                    self._context
                        .set_model_summary(self._controls.summary_label());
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
            SessionEvent::Commands(commands) => {
                self._native_commands = commands
                    .into_iter()
                    .filter(|cmd| {
                        cmd.starts_with('/')
                            && cmd.len() <= 128
                            && !cmd.chars().any(char::is_control)
                    })
                    .take(512)
                    .collect();
                self._cached_completions =
                    Self::_build_completions(self._provider, &self._native_commands);
            }
            SessionEvent::DraftConfigured {
                config,
                modes,
                metadata
            } => {
                if self._session.is_none() {
                    self._controls.replace(&config);
                    self._context
                        .set_model_summary(self._controls.summary_label());
                    if !metadata.is_empty() {
                        self._context.policy = metadata;
                    }
                    if modes.is_some() {
                        self._modes.replace(modes);
                    }
                    self._submissions.complete_config();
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
                self._controls.replace(&config);
                self._context
                    .set_model_summary(self._controls.summary_label());
                self._context.policy = metadata;
                if let Some(modes) = modes {
                    self._modes.replace(Some(modes));
                }
                self._modes.pending = pending;
                self._submissions.complete_config();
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
                    self._native_commands.clear();
                    self._cached_completions = Self::_build_completions(self._provider, &[]);
                    self._submissions.rebind();
                }
                self._controls.replace(&[]);
                self._modes.replace(None);
                self._context.set_model_summary(None);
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
                self._controls.replace(&session.controls);
                self._context
                    .set_model_summary(self._controls.summary_label());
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
            SessionEvent::TurnStarted => {
                self._submissions.start_native_turn();
            }
            SessionEvent::TurnFinished { result } => {
                self._finish_turn(None, result);
            }
            SessionEvent::Finished { submission, result } => {
                self._finish_turn(Some(submission), result);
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
        self._needs_directory = false;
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
        view_id: &str,
        event: nanika_protocol::ViewEvent
    ) -> Result<ConversationAction, String> {
        use nanika_protocol::ViewEvent;
        if matches!(event, ViewEvent::Invalidated | ViewEvent::Resumed) {
            // Each replacement publication advances, even when a coalesced notice
            // arrives after the latest native update was already delivered.
            self._revision += 1;
            return Ok(ConversationAction::None);
        }
        let expected_view = self.child_view().unwrap_or("conversation");
        if view_id != expected_view {
            return Err("view event does not match active view".into());
        }
        if self._modes_open {
            if let Some(mode) = self._modes.event(event)? {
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

    pub(crate) fn update_error_explanation(
        &mut self,
        error: &str,
        explanation: nanika_protocol::LocalizedText
    ) -> bool {
        if self
            ._transcript
            .update_error_explanation(error, explanation)
        {
            self._revision += 1;
            true
        } else {
            false
        }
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

    fn _finish_turn(
        &mut self,
        submission: Option<u32>,
        result: std::io::Result<nanika_extension_chat::ProviderTurnOutcome>
    ) {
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
        let settled = match &text_result {
            Ok(()) => Ok(()),
            Err(error) => Err(error.as_str())
        };
        if let Some(submission) = submission {
            self._submissions.complete_prompt(submission, settled);
        } else {
            self._submissions.complete_native_turn(settled);
        }
    }

    fn _record_error(&mut self, error: &str) {
        let explanation = self._provider.adapter().explain_error(error);
        self._transcript.record_error(error, explanation);
    }

    fn _build_completions(provider: Provider, native_commands: &[String]) -> Vec<String> {
        let adapter = provider.adapter();
        let mut merged = Vec::new();
        let mut seen_heads = std::collections::HashSet::new();
        for command in adapter
            .completions()
            .into_iter()
            .chain(native_commands.iter().cloned())
        {
            if merged.len() >= 64 {
                break;
            }
            if command.starts_with('/')
                && command.len() <= 128
                && !command.chars().any(char::is_control)
                && let Some(head) = command.split_whitespace().next()
                && seen_heads.insert(head.to_owned())
            {
                merged.push(command);
            }
        }
        merged
    }
}

#[cfg(test)]
#[path = "../tests/ChatConversation.rs"]
mod tests;
