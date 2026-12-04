use crate::provider_view::ProviderView;
use nanika_extension_chat::{ChatConfig, ProviderInstallation};
use nanika_protocol::{Message, PROTOCOL_NAME, ProtocolError};

/// Ordinary extension lifecycle. Provider execution will use the same admitted configuration.
#[derive(Default)]
pub(crate) struct ChatProcess {
    _conversation: Option<crate::chat_conversation::ChatConversation>,
    _active_owner: u64,
    _next_owner: u64,
    _retained: std::collections::BTreeMap<u64, crate::retained_conversation::RetainedConversation>,
    _retire: Vec<u64>,
    _session_start: Option<(nanika_platform::ResolvedExecutable, std::path::PathBuf)>,
    _configuration: Option<ChatConfig>,
    _connection_settings: Option<nanika_extension_chat::ProviderSettings>,
    _restarting: bool,
    _close_requested: bool,
    _history_close_requested: bool,
    _state: nanika_extension_chat::SessionState,
    _waiting_for_state: bool,
    _ignore_saved_selection: bool,
    _initial_session: Option<nanika_extension_chat::session::SessionLocator>,
    _selected: Option<nanika_extension_chat::SavedProviderSession>,
    _state_deadline: Option<std::time::Instant>,
    _providers: ProviderView,
    _providers_dirty: bool,
    _providers_from_conversation: bool,
    _providers_root_open: bool,
    _pending_invoke: Option<(String, u64)>,
    _entry_connecting: bool,
    _entry_failure: bool,
    _remember_provider: bool,
    _scan_requested: bool,
    _scan_filtered: bool,
    _ticket: Option<u64>,
    _worker_running: bool,
    _session_executable: Option<nanika_platform::ResolvedExecutable>,
    _reported_work: bool,
    _notice: bool
}

impl ChatProcess {
    pub(crate) fn history_connection(
        &self
    ) -> Option<(nanika_platform::ResolvedExecutable, std::path::PathBuf)> {
        Some((
            self._session_executable.clone()?,
            // History is read-only provider inventory, independent of the visible workspace.
            std::env::temp_dir()
        ))
    }

    pub(crate) fn take_history_close(&mut self) -> bool {
        std::mem::take(&mut self._history_close_requested)
    }

    pub(crate) fn discovery_pending(&self) -> bool {
        self._providers.scanning || self._scan_requested || self._ticket.is_some()
    }

    pub(crate) fn take_read_only_command(
        &mut self
    ) -> Option<nanika_extension_chat::session::SessionCommand> {
        let conversation = self._conversation.as_mut()?;
        let index = conversation
            .commands
            .iter()
            .position(|command| command.is_read_only())?;
        conversation.commands.remove(index)
    }

    pub(crate) fn take_background_start(
        &mut self
    ) -> Option<(
        u64,
        nanika_extension_chat::Provider,
        nanika_platform::ResolvedExecutable,
        std::path::PathBuf,
        Option<nanika_extension_chat::session::SessionLocator>
    )> {
        let owners: Vec<u64> = self._retained.keys().copied().collect();
        for owner in owners {
            let (provider, executable, directory) = {
                let Some(retained) = self._retained.get(&owner) else {
                    continue;
                };
                let Some(start) = &retained.start else {
                    continue;
                };
                if start.restore_saved || retained.retiring {
                    continue;
                }
                let executable = start
                    .executable
                    .clone()
                    .or_else(|| self._admitted_executable(retained.conversation.provider));
                let directory = start
                    .initial
                    .as_ref()
                    .map(|initial| initial.directory.clone())
                    .or_else(|| retained.conversation.context.directory.clone())
                    .or_else(|| {
                        retained
                            .selected
                            .as_ref()
                            .map(|selected| selected.session.directory.clone())
                            .filter(|directory| !directory.as_os_str().is_empty())
                    })
                    .or_else(|| {
                        self._state
                            .saved
                            .as_ref()
                            .filter(|saved| {
                                retained.selected.as_ref().is_some_and(|selected| {
                                    saved.matches(
                                        selected.provider,
                                        &selected.executable,
                                        &selected.data_root
                                    )
                                })
                            })
                            .map(|saved| saved.session.directory.clone())
                            .filter(|directory| !directory.as_os_str().is_empty())
                    })
                    .or_else(|| {
                        self._configuration
                            .as_ref()
                            .and_then(|config| config.directory.clone())
                            .filter(|directory| !directory.as_os_str().is_empty())
                    });
                (retained.conversation.provider, executable, directory)
            };
            let Some(executable) = executable else {
                if !self._providers.scanning
                    && let Some(retained) = self._retained.get_mut(&owner)
                {
                    retained.start = None;
                    retained.closed = true;
                    retained.conversation.disconnected(
                        "The agent could not be started. Reopen this conversation and try again."
                    );
                }
                continue;
            };
            let Some(directory) = directory else {
                if let Some(retained) = self._retained.get_mut(&owner) {
                    retained.start = None;
                    retained.closed = true;
                    retained
                        .conversation
                        .disconnected("Choose a working directory before starting this agent.");
                }
                continue;
            };
            let retained = self._retained.get_mut(&owner)?;
            let initial = retained.start.take().and_then(|start| start.initial);
            retained.closed = false;
            return Some((owner, provider, executable, directory, initial));
        }
        None
    }

    pub(crate) fn take_background_command(
        &mut self
    ) -> Option<(u64, nanika_extension_chat::session::SessionCommand)> {
        self._retained.iter_mut().find_map(|(owner, retained)| {
            if retained.closed || retained.retiring || retained.start.is_some() {
                return None;
            }
            retained
                .conversation
                .commands
                .pop_front()
                .map(|command| (*owner, command))
        })
    }

    pub(crate) fn background_command_failed(
        &mut self,
        owner: u64,
        command: nanika_extension_chat::session::SessionCommand,
        error: &str
    ) {
        if let Some(retained) = self._retained.get_mut(&owner) {
            retained.conversation.command_failed(command, error);
        }
    }

    pub(crate) fn requeue_command(
        &mut self,
        command: nanika_extension_chat::session::SessionCommand
    ) {
        if let Some(conversation) = &mut self._conversation {
            conversation.commands.push_front(command);
        }
    }

    pub(crate) fn requeue_background_command(
        &mut self,
        owner: u64,
        command: nanika_extension_chat::session::SessionCommand
    ) {
        if let Some(retained) = self._retained.get_mut(&owner) {
            retained.conversation.commands.push_front(command);
        }
    }

    pub(crate) fn active_owner(&self) -> u64 {
        self._active_owner
    }

    pub(crate) fn take_retired(&mut self) -> Vec<u64> {
        std::mem::take(&mut self._retire)
    }

    pub(crate) fn owned_event(
        &mut self,
        owner: u64,
        event: nanika_extension_chat::session::SessionEvent
    ) {
        if owner == self._active_owner {
            self.session_event(event);
            return;
        }
        if let Some(retained) = self._retained.get_mut(&owner) {
            if let nanika_extension_chat::session::SessionEvent::Resumable { locator } = &event
                && let Some(selected) = &mut retained.selected
            {
                selected.session = locator.clone();
            }
            retained.conversation.receive(event);
            if !retained.conversation.has_background_work()
                && !retained.closed
                && !retained.retiring
            {
                self._retire.push(owner);
                retained.retiring = true;
            }
        }
    }

    pub(crate) fn owned_closed(&mut self, owner: u64, error: Option<&str>) {
        if owner == self._active_owner {
            self.session_closed(error);
            return;
        }
        if let Some(retained) = self._retained.get_mut(&owner) {
            retained.closed = true;
            retained.retiring = false;
            if let Some(error) = error {
                retained.start = None;
                retained.conversation.disconnected(error);
            }
        }
    }

    pub(crate) fn handle(&mut self, message: Message) -> Option<Message> {
        let request_id = _request_id(&message);
        match message {
            Message::Initialize {
                request_id,
                protocol,
                configuration
            } => {
                if protocol != PROTOCOL_NAME {
                    return Some(_error(
                        Some(request_id),
                        "unsupported_protocol",
                        "error-unsupported-protocol"
                    ));
                }
                if self._configuration.is_some() {
                    return Some(_error(
                        Some(request_id),
                        "already_initialized",
                        "error-already-initialized"
                    ));
                }
                match ChatConfig::from_configuration(&configuration) {
                    Ok(configuration) => {
                        self._configuration = Some(configuration);
                        Some(Message::Initialized {
                            request_id,
                            protocol: PROTOCOL_NAME.into()
                        })
                    }
                    Err(_) => Some(_error(
                        Some(request_id),
                        "invalid_configuration",
                        "error-invalid-configuration"
                    ))
                }
            }
            _ if self._configuration.is_none() => Some(_error(
                request_id,
                "not_initialized",
                "error-not-initialized"
            )),
            Message::StateResponse {
                request_id,
                response
            } => {
                self._state_response(&request_id, response);
                None
            }
            Message::ConfigurationChanged {
                request_id,
                configuration
            } => match ChatConfig::from_configuration(&configuration) {
                Ok(configuration) => {
                    let directory = configuration.directory.clone().filter(|_| {
                        self._conversation
                            .as_ref()
                            .is_some_and(|conversation| conversation.needs_directory())
                    });
                    if let Some(conversation) = &mut self._conversation {
                        let changed = self._connection_settings.as_ref()
                            != configuration.providers.iter().find(|provider| {
                                provider.provider == conversation.provider && provider.enabled
                            });
                        if changed {
                            self._session_executable = None;
                        }
                        conversation.connection_changed = changed;
                        conversation.revision += 1;
                        self._notice |= conversation.open;
                    }
                    self._configuration = Some(configuration);
                    self._history_close_requested = true;
                    self._ticket = None;
                    let needs_background_scan = self._retained.values().any(|retained| {
                        retained
                            .start
                            .as_ref()
                            .is_some_and(|start| !start.restore_saved && start.executable.is_none())
                    });
                    self._providers.installations.clear();
                    self._providers_dirty = true;
                    self._scan_requested = self._providers.open || needs_background_scan;
                    self._providers.scanning = self._scan_requested;
                    self._notice |= self._providers.open;
                    self._replace_collection();
                    self._advance();
                    if let Some(directory) = directory {
                        self._start_directory(directory);
                    }
                    Some(Message::ConfigurationApplied { request_id })
                }
                Err(_) => Some(_error(
                    Some(request_id),
                    "invalid_configuration",
                    "error-invalid-configuration"
                ))
            },
            Message::Query {
                request_id,
                generation,
                ..
            } => Some(Message::Snapshot {
                request_id,
                generation,
                complete: true,
                replace: true,
                removed: Vec::new(),
                entries: Vec::new()
            }),
            Message::Invoke {
                request_id,
                generation,
                entry_id,
                action_id
            } if entry_id == "chat" && action_id == nanika_protocol::VIEW_OPEN_ACTION_ID => {
                if self._pending_invoke.is_some() {
                    return Some(_error(
                        Some(request_id),
                        "invocation_pending",
                        "error-invalid-view-event"
                    ));
                }
                self._pending_invoke = Some((request_id, generation));
                self._entry_failure = false;
                if !self._state.loaded()
                    && !self._state.pending()
                    && let Err(error) = self._state.read()
                {
                    self._state_failed(error);
                }
                self.take_invocation_result()
            }
            Message::ViewEvent {
                request_id,
                generation,
                view_id,
                revision,
                event
            } => {
                if matches!(view_id.as_str(), "conversation" | "history" | "modes") {
                    return self
                        ._conversation_event(request_id, generation, revision, &view_id, event);
                }
                if self._provider_route_open(&view_id)
                    && revision > 0
                    && revision <= self._providers.revision
                    && let nanika_protocol::ViewEvent::ActionInvoked {
                        action_id,
                        item_id: Some(item),
                        ..
                    } = &event
                    && action_id == "chat"
                    && let Some(provider) = nanika_extension_chat::Provider::ALL
                        .into_iter()
                        .find(|provider| provider.id() == item)
                {
                    return Some(self._open_provider(provider, request_id, generation, revision));
                }
                if !self._provider_route_open(&view_id)
                    || revision == 0
                    || revision > self._providers.revision
                    || !self._event(event)
                {
                    return Some(_error(
                        Some(request_id),
                        "invalid_view_event",
                        "error-invalid-view-event"
                    ));
                }
                self._advance();
                Some(Message::ViewUpdated {
                    request_id,
                    generation,
                    view_id,
                    revision: self._providers.revision,
                    effect: nanika_protocol::NavigationEffect::None,
                    view: Some(self._providers.publication())
                })
            }
            Message::ViewClose {
                request_id,
                view_id
            } if matches!(view_id.as_str(), "history" | "modes") => {
                if let Some(conversation) = &mut self._conversation {
                    conversation.close_child(&view_id);
                }
                Some(Message::ViewClosed {
                    request_id,
                    view_id
                })
            }
            Message::ViewClose {
                request_id,
                view_id
            } if view_id == "conversation" => {
                if let Some(conversation) = &mut self._conversation {
                    conversation.open = false;
                }
                Some(Message::ViewClosed {
                    request_id,
                    view_id
                })
            }
            Message::TextRead {
                request_id,
                generation,
                view_id,
                read
            } if self._provider_route_open(&view_id) => Some(
                match match &read {
                    nanika_protocol::SourceRead::Text(read) => self._providers.read(read),
                    _ => None
                } {
                    Some(chunk) => Message::TextReadResult {
                        request_id,
                        generation,
                        chunk: chunk.into()
                    },
                    None => _error(
                        Some(request_id),
                        "text_unavailable",
                        "error-conversation-text-unavailable"
                    )
                }
            ),
            Message::TextRead {
                request_id,
                generation,
                view_id,
                read
            } if view_id == "conversation" => Some(
                match self
                    ._conversation
                    .as_ref()
                    .filter(|conversation| conversation.open)
                    .and_then(|conversation| conversation.read_source(&read))
                {
                    Some(chunk) => Message::TextReadResult {
                        request_id,
                        generation,
                        chunk
                    },
                    None => _error(
                        Some(request_id),
                        "text_unavailable",
                        "error-conversation-text-unavailable"
                    )
                }
            ),
            Message::ViewClose {
                request_id,
                view_id
            } if matches!(view_id.as_str(), "providers" | "provider-switch") => {
                // Root inventory and nested switcher share presentation, never route identity.
                if view_id == "providers" {
                    self._providers_root_open = false;
                } else {
                    self._providers_from_conversation = false;
                }
                self._providers.open =
                    self._providers_root_open || self._providers_from_conversation;
                self._notice &= self._providers.open;
                Some(Message::ViewClosed {
                    request_id,
                    view_id
                })
            }
            Message::Refresh {
                request_id,
                generation
            } => {
                if self._providers.open {
                    self._begin_scan();
                    self._notice = true;
                }
                Some(Message::Refreshed {
                    request_id,
                    generation
                })
            }
            Message::PrepareEntries { .. } | Message::Cancel { .. } => None,
            _ => Some(_error(
                request_id,
                "unsupported_message",
                "error-unsupported-message"
            ))
        }
    }
    /// Resolve entry once from acknowledged preferences. Background refreshes never navigate.
    pub(crate) fn take_invocation_result(&mut self) -> Option<Message> {
        self._pending_invoke.as_ref()?;
        if std::mem::take(&mut self._entry_failure) {
            let (request_id, _) = self._pending_invoke.take().unwrap();
            return Some(_error(
                Some(request_id),
                "state_unavailable",
                "error-chat-state-unavailable"
            ));
        }
        if !self._state.loaded() {
            return None;
        }
        let preferred = self
            ._state
            .preferred
            .is_some_and(|provider| provider.adapter().is_ok())
            && self._configuration.as_ref().is_some_and(|config| {
                config.providers.iter().any(|provider| {
                    Some(provider.provider) == self._state.preferred && provider.enabled
                })
            });
        let (request_id, generation) = self._pending_invoke.take().unwrap();
        self._providers_from_conversation = false;
        if preferred {
            if self
                ._conversation
                .as_ref()
                .is_none_or(|view| view.connection_changed)
            {
                // Publish a responsive conversation before any executable resolution or CLI I/O.
                self._conversation
                    .get_or_insert_with(Default::default)
                    .discovering();
                self._entry_connecting = true;
                self._begin_scan();
            }
            let conversation = self._conversation.as_mut().unwrap();
            conversation.provider = self._state.preferred.unwrap();
            conversation.reopen();
            return Some(Message::Result {
                request_id,
                generation,
                effect: nanika_protocol::NavigationEffect::Push {
                    view_id: "conversation".into(),
                    revision: conversation.revision,
                    view: Box::new(conversation.publication())
                }
            });
        }
        self._providers.open = true;
        self._providers_root_open = true;
        self._begin_scan();
        Some(Message::Result {
            request_id,
            generation,
            effect: nanika_protocol::NavigationEffect::Push {
                view_id: "providers".into(),
                revision: self._providers.revision,
                view: Box::new(self._providers.publication())
            }
        })
    }

    pub(crate) fn take_discovery_request(&mut self) -> Option<ChatConfig> {
        if !std::mem::take(&mut self._scan_requested) {
            return None;
        }
        let mut configuration = self._configuration.clone()?;
        self._scan_filtered = self._entry_connecting && !self._providers.open;
        if self._scan_filtered {
            // Opening the remembered provider must never probe unrelated CLIs.
            configuration
                .providers
                .retain(|settings| settings.provider == self.provider());
        }
        Some(configuration)
    }

    pub(crate) fn take_session_start(
        &mut self
    ) -> Option<(
        nanika_platform::ResolvedExecutable,
        std::path::PathBuf,
        Option<nanika_extension_chat::session::SessionLocator>
    )> {
        if self._waiting_for_state || self._restarting {
            return None;
        }
        // Resolve directory setup at the launch boundary for both cached and freshly read state.
        // An absent preference is not a CLI startup failure.
        if self._initial_session.is_none()
            && self
                ._session_start
                .as_ref()
                .is_some_and(|(_, directory)| directory.as_os_str().is_empty())
        {
            self._session_start = None;
            if let Some(conversation) = &mut self._conversation {
                conversation.choose_directory();
                self._notice |= conversation.open;
            }
            return None;
        }
        self._session_start.take().map(|(executable, directory)| {
            let initial_session = self._initial_session.take();
            // Spawn in the restored workspace too. A stale new-session preference
            // must not prevent the CLI from loading an otherwise valid native locator.
            let directory = initial_session
                .as_ref()
                .map(|locator| locator.directory.clone())
                .unwrap_or(directory);
            self._worker_running = true;
            if let Some(conversation) = &mut self._conversation {
                conversation.state_pending();
            }
            (executable, directory, initial_session)
        })
    }

    pub(crate) fn take_state_request(&mut self) -> Option<Message> {
        let request = self._state.take_request()?;
        self._state_deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(15));
        Some(request)
    }

    pub(crate) fn provider(&self) -> nanika_extension_chat::Provider {
        self._conversation
            .as_ref()
            .map(|view| view.provider)
            .unwrap_or(nanika_extension_chat::Provider::Codex)
    }

    pub(crate) fn state_wait(&self) -> Option<std::time::Duration> {
        self._state_deadline
            .map(|deadline| deadline.saturating_duration_since(std::time::Instant::now()))
    }

    pub(crate) fn state_expired(&mut self) {
        self._state_deadline = None;
        if self._state.expire() {
            self._state_failed(
                "Session selection acknowledgement timed out. Retry to reconcile the saved session."
            );
        }
    }

    pub(crate) fn take_session_command(
        &mut self
    ) -> Option<nanika_extension_chat::session::SessionCommand> {
        let conversation = self._conversation.as_mut()?;
        // Navigation/history are independent of queued native mutations. A pending
        // first prompt must not prevent New from transferring it to its own worker.
        let navigation = conversation.commands.iter().position(|command| {
            matches!(
                command,
                nanika_extension_chat::session::SessionCommand::New { .. }
                    | nanika_extension_chat::session::SessionCommand::Load { .. }
                    | nanika_extension_chat::session::SessionCommand::History { .. }
            )
        });
        let mut command = match navigation {
            Some(index) => conversation.commands.remove(index),
            None => conversation.commands.pop_front()
        }?;
        if let nanika_extension_chat::session::SessionCommand::New { directory } = &mut command
            && let Some(configured) = self
                ._configuration
                .as_ref()
                .and_then(|config| config.directory.clone())
        {
            *directory = configured;
        }
        if let nanika_extension_chat::session::SessionCommand::New { directory } = &command {
            let owner = self
                ._next_owner
                .checked_add(1)
                .expect("worker identity exhausted");
            self._next_owner = owner;
            let replacement = self._conversation.as_ref().and_then(|current| {
                current
                    .last_operation_submission()
                    .map(|submission_id| (submission_id, current.binding().to_owned()))
            });
            let mut draft = self
                ._conversation
                .as_ref()?
                .fresh_draft(directory.clone(), owner);
            draft.connection_changed = self
                ._conversation
                .as_ref()
                .is_some_and(|current| current.connection_changed);
            if let Some((submission_id, previous_binding)) = replacement {
                draft.acknowledge_replacement(submission_id, previous_binding);
            }
            self._conversation.as_mut()?.transfer_history(&mut draft);
            self._park_current();
            self._active_owner = owner;
            self._ignore_saved_selection = true;
            self._conversation = Some(draft);
            if let Some(selected) = &mut self._selected {
                selected.session.session_id.clear();
                selected.session.directory = directory.clone();
            }
            self._worker_running = false;
            self._restarting = false;
            self._close_requested = false;
            self._initial_session = None;
            self._session_start = None;
            self._waiting_for_state = false;
            if let Err(error) = self._state.clear_selection() {
                self._state_failed(error);
            }
            self._notice = true;
            return None;
        }
        if let nanika_extension_chat::session::SessionCommand::Load { session, .. } = &command {
            if self
                ._conversation
                .as_ref()
                .and_then(|view| view.native_session())
                == Some(session.as_str())
            {
                self._conversation.as_mut()?.close_history();
                self._notice = true;
                return None;
            }
            let owner = self._retained.iter().find_map(|(owner, retained)| {
                (retained.conversation.native_session() == Some(session.as_str())).then_some(*owner)
            });
            if let Some(owner) = owner {
                let next_revision = self
                    ._conversation
                    .as_ref()?
                    .revision
                    .max(self._retained.get(&owner)?.conversation.revision)
                    + 1;
                let missing_prerequisite = {
                    let retained = self._retained.get(&owner)?;
                    if let Some(start) = &retained.start {
                        start
                            .executable
                            .as_ref()
                            .or(self._session_executable.as_ref())
                            .is_none()
                            || retained.conversation.context.directory.is_none()
                    } else if retained.retiring {
                        self._session_executable.is_none()
                            || retained.conversation.context.directory.is_none()
                    } else {
                        false
                    }
                };
                if missing_prerequisite {
                    if let Some(conversation) = &mut self._conversation {
                        conversation.command_failed(
                            command,
                            "The selected CLI or working directory is unavailable. Switch agent or check Chat settings."
                        );
                        self._notice = true;
                    }
                    return None;
                }
                let mut retained = self._retained.remove(&owner)?;
                // The host route survives session switches, so its revision must never
                // move backwards when an older retained conversation becomes visible.
                retained.conversation.revision = next_revision;
                self._conversation
                    .as_mut()?
                    .transfer_history(&mut retained.conversation);
                self._park_current();
                self._active_owner = owner;
                self._conversation = Some(retained.conversation);
                self._selected = retained.selected;
                self._worker_running =
                    retained.retiring || !retained.closed && retained.start.is_none();
                self._restarting = retained.retiring;
                self._ignore_saved_selection = true;
                self._initial_session = retained
                    .start
                    .as_ref()
                    .and_then(|start| start.initial.clone());
                self._session_start = retained.start.and_then(|start| {
                    Some((
                        start
                            .executable
                            .or_else(|| self._session_executable.clone())?,
                        self._conversation.as_ref()?.context.directory.clone()?
                    ))
                });
                if retained.retiring && self._session_start.is_none() {
                    self._initial_session = self
                        ._selected
                        .as_ref()
                        .filter(|selected| !selected.session.session_id.is_empty())
                        .map(|selected| selected.session.clone());
                    self._session_start = Some((
                        self._session_executable.clone()?,
                        self._conversation.as_ref()?.context.directory.clone()?
                    ));
                }
                self._conversation.as_mut()?.close_history();
                self._conversation.as_mut()?.reopen();
                self._notice = true;
                if let Some(saved) = self._selected.clone()
                    && !saved.session.session_id.is_empty()
                    && let Err(error) = self._state.save(saved)
                {
                    self._state_failed(error);
                }
                return None;
            }
        }
        if let nanika_extension_chat::session::SessionCommand::Load { session, directory } =
            &command
        {
            let executable = self
                ._session_executable
                .clone()
                .or_else(|| self._admitted_executable(self.provider()));
            let Some(executable) = executable else {
                if let Some(conversation) = &mut self._conversation {
                    conversation.command_failed(
                        command,
                        "The selected CLI is unavailable. Switch agent or check Chat settings."
                    );
                    self._notice = true;
                }
                return None;
            };
            if directory.as_os_str().is_empty() || !directory.is_absolute() {
                if let Some(conversation) = &mut self._conversation {
                    conversation.command_failed(
                        command,
                        "The conversation's working folder is unavailable."
                    );
                    self._notice = true;
                }
                return None;
            }
            let directory = directory.clone();
            let session = session.clone();
            self._next_owner += 1;
            let mut view = self
                ._conversation
                .as_ref()?
                .fresh_draft(directory.clone(), self._next_owner);
            view.connection_changed = self
                ._conversation
                .as_ref()
                .is_some_and(|current| current.connection_changed);
            if let Some(current) = &self._conversation {
                view.set_loading_title(current.loading_title());
            }
            view.reconnecting();
            self._conversation.as_mut()?.transfer_history(&mut view);
            self._park_current();
            self._active_owner = self._next_owner;
            self._conversation = Some(view);
            self._worker_running = false;
            self._restarting = false;
            self._close_requested = false;
            self._waiting_for_state = false;
            self._ignore_saved_selection = true;
            self._initial_session = Some(nanika_extension_chat::session::SessionLocator {
                session_id: session,
                directory: directory.clone()
            });
            if let Some(selected) = &mut self._selected {
                selected.session = self._initial_session.clone().unwrap();
            }
            self._session_start = Some((executable, directory));
            self._notice = true;
            return None;
        }
        // History has its own read-only worker and does not depend on the active worker.
        if matches!(
            command,
            nanika_extension_chat::session::SessionCommand::History { .. }
        ) {
            return Some(command);
        }
        // Startup is an internal dependency, not a failed send. Keep effects in order until
        // the native worker exists; take_session_start releases this condition only at handoff.
        if self._entry_connecting
            || self._session_start.is_some()
            || self._waiting_for_state
            || self._restarting
        {
            self._conversation.as_mut()?.commands.push_front(command);
            return None;
        }
        if !self._worker_running {
            if self._session_executable.is_none() {
                // A new explicit input retries discovery after an actual launch/discovery failure.
                self._entry_connecting = true;
                self._begin_scan();
                self._conversation.as_mut()?.commands.push_front(command);
                return None;
            }
            if let (Some(executable), Some(directory)) = (
                &self._session_executable,
                self._conversation
                    .as_ref()
                    .and_then(|view| view.context.directory.clone())
            ) {
                self._initial_session = self
                    ._selected
                    .as_ref()
                    .filter(|saved| !saved.session.session_id.is_empty())
                    .map(|saved| saved.session.clone());
                self._session_start = Some((executable.clone(), directory));
                self._conversation.as_mut()?.commands.push_front(command);
                return None;
            }
        }
        Some(command)
    }

    pub(crate) fn session_event(&mut self, event: nanika_extension_chat::session::SessionEvent) {
        // Drain the old worker's FIFO until its terminal event before admitting its replacement.
        if self._restarting {
            return;
        }
        use nanika_extension_chat::session::SessionEvent;
        if let SessionEvent::Draft { .. } = &event {
            if let Some(selected) = &mut self._selected {
                selected.session.session_id.clear();
            }
            if self._state.saved.is_some()
                && let Err(error) = self._state.clear_selection()
            {
                self._state_failed(error);
            }
        }
        let native_id = match &event {
            SessionEvent::Created(session, directory, _) => {
                // Publish immediately so first-turn deltas cannot race the state write.
                // Codex has not acknowledged any turn yet; this ID is not resumable.
                if let Some(selected) = &mut self._selected {
                    selected.session.session_id = session.session_id.to_string();
                    selected.session.directory = directory.clone();
                }
                None
            }
            SessionEvent::Resumable { locator } => {
                if self
                    ._state
                    .saved
                    .as_ref()
                    .is_some_and(|saved| saved.session == *locator)
                {
                    return;
                }
                Some((locator.session_id.clone(), locator.directory.clone()))
            }
            SessionEvent::CreationIncomplete { locator, .. } => {
                if let Some(selected) = &mut self._selected {
                    selected.session = locator.clone();
                }
                None
            }
            SessionEvent::Loaded {
                session,
                directory,
                result: Ok(_),
                ..
            } => Some((session.clone(), directory.clone())),
            _ => None
        };
        if let (Some((id, directory)), Some(selected)) = (native_id, &mut self._selected) {
            selected.session.session_id = id;
            selected.session.directory = directory;
            let saved = selected.clone();
            if let Err(error) = self._state.save(saved) {
                self._state_failed(error);
            }
        }
        if let Some(conversation) = &mut self._conversation {
            let before = conversation.revision;
            conversation.receive(event);
            self._notice |= (conversation.open || conversation.child_view() == Some("history"))
                && conversation.revision != before;
        }
    }

    pub(crate) fn session_disconnected(&mut self, error: &str) {
        self._worker_running = false;
        if let Some(conversation) = &mut self._conversation {
            conversation.disconnected(error);
            self._notice |= conversation.open;
        }
    }

    pub(crate) fn take_session_close(&mut self) -> bool {
        std::mem::take(&mut self._close_requested)
    }

    pub(crate) fn session_closed(&mut self, error: Option<&str>) {
        if std::mem::take(&mut self._restarting) {
            self._worker_running = false;
            if let Some(error) = error {
                self._session_start = None;
                self.session_disconnected(error);
            }
        } else {
            self.session_disconnected(error.unwrap_or("Provider disconnected."));
        }
    }

    pub(crate) fn command_failed(
        &mut self,
        command: nanika_extension_chat::session::SessionCommand,
        error: &str
    ) {
        if let Some(conversation) = &mut self._conversation {
            conversation.command_failed(command, error);
            self._notice |= conversation.open;
        }
    }

    pub(crate) fn stop_failed(&mut self, error: &str) {
        if let Some(conversation) = &mut self._conversation {
            conversation.stop_failed(error);
            self._notice |= conversation.open;
        }
    }

    pub(crate) fn refresh_conversation_reply(&self, response: &mut Message) {
        if let Message::ViewUpdated {
            effect:
                nanika_protocol::NavigationEffect::Push {
                    view_id,
                    revision,
                    view
                },
            ..
        } = response
            && view_id == "conversation"
            && let Some(conversation) = &self._conversation
        {
            *revision = conversation.revision;
            *view = Box::new(conversation.publication_for("conversation"));
            return;
        }
        if let Message::ViewUpdated {
            view_id,
            revision,
            view,
            effect,
            ..
        } = response
            && view_id == "conversation"
            && !matches!(
                effect,
                nanika_protocol::NavigationEffect::Push { .. }
                    | nanika_protocol::NavigationEffect::Promote { .. }
            )
            && let Some(conversation) = &self._conversation
        {
            *revision = conversation.revision;
            *view = Some(conversation.publication_for("conversation"));
        }
    }

    pub(crate) fn started(&mut self, ticket: u64) {
        self._ticket = Some(ticket);
    }

    pub(crate) fn complete(
        &mut self,
        ticket: u64,
        result: std::io::Result<Vec<ProviderInstallation>>
    ) {
        if self._ticket != Some(ticket) {
            return;
        }
        self._ticket = None;
        self._providers.scanning = false;
        self._providers.failure = result.is_err();
        if let Ok(installations) = result {
            self._providers.installations = installations;
            if !self._scan_filtered {
                self._providers_dirty = false;
            }
        }
        self._scan_filtered = false;
        self._replace_collection();
        self._advance();
        self._notice = self._providers.open;
        if std::mem::take(&mut self._entry_connecting) {
            if let Err(error) = self._connect_provider(self.provider()) {
                if self._worker_running {
                    if let Some(conversation) = &mut self._conversation {
                        conversation.reconnect_failed(error.message);
                    }
                } else {
                    self.session_disconnected(
                        "The selected CLI is unavailable. Switch provider or check Chat settings."
                    );
                }
            }
            self._notice |= self._conversation.as_ref().is_some_and(|view| view.open);
        }
    }

    pub(crate) fn work_notice(&mut self) -> Option<Message> {
        let active = self._has_background_work();
        if active == self._reported_work {
            return None;
        }
        self._reported_work = active;
        Some(Message::BackgroundWorkChanged { active })
    }

    fn _park_current(&mut self) {
        if let Some(mut conversation) = self._conversation.take() {
            conversation.open = false;
            let start = ((!self._worker_running || self._restarting)
                && conversation.has_background_work())
            .then(|| crate::pending_session_start::PendingSessionStart {
                executable: self._session_executable.clone(),
                initial: self._initial_session.clone(),
                restore_saved: self._waiting_for_state && !self._ignore_saved_selection
            });
            let closed = !self._worker_running && start.is_none();
            let retiring =
                self._restarting || self._worker_running && !conversation.has_background_work();
            if retiring && !self._restarting {
                self._retire.push(self._active_owner);
            }
            if !conversation.has_background_work() && conversation.native_session().is_none() {
                return;
            }
            if self._retained.len() >= 32
                && let Some(owner) = self._retained.iter().find_map(|(owner, retained)| {
                    (!retained.conversation.has_background_work()
                        && retained.conversation.native_session().is_some())
                    .then_some(*owner)
                })
            {
                self._retained.remove(&owner);
            }
            self._retained.insert(
                self._active_owner,
                crate::retained_conversation::RetainedConversation {
                    conversation,
                    selected: self._selected.clone(),
                    start,
                    retiring,
                    closed
                }
            );
        }
    }

    fn _has_background_work(&self) -> bool {
        self._retained
            .values()
            .any(|retained| retained.conversation.has_background_work())
            || self
                ._conversation
                .as_ref()
                .is_some_and(|view| view.has_background_work())
    }

    pub(crate) fn notice(&mut self) -> Option<Message> {
        let context = self
            ._conversation
            .as_ref()
            .filter(|conversation| !conversation.connection_changed)
            .filter(|_| {
                self._selected.as_ref().is_some_and(|selected| {
                    self._providers.installations.iter().any(|installation| {
                        installation.provider == selected.provider
                            && installation.executable.as_ref().is_some_and(|executable| {
                                executable.candidate.canonical_path == selected.executable
                            })
                    })
                })
            })
            .map(|conversation| conversation.context.metadata(conversation.provider))
            .unwrap_or_default();
        let provider = self._selected.as_ref().map(|selected| selected.provider);
        if context != self._providers.session_context
            || provider != self._providers.session_provider
        {
            self._providers.session_provider = provider;
            self._providers.session_context = context;
            self._advance();
            self._notice |= self._providers.open;
        }
        std::mem::take(&mut self._notice).then_some(Message::ViewsChanged {
            text: nanika_protocol::TextInvalidation { documents: None }
        })
    }

    fn _state_failed(&mut self, error: &str) {
        for retained in self._retained.values_mut() {
            if retained
                .start
                .as_ref()
                .is_some_and(|start| start.restore_saved)
            {
                retained.start = None;
                retained.closed = true;
                retained.conversation.disconnected(error);
            }
        }
        self._entry_failure |= self._pending_invoke.is_some();
        if let Some(conversation) = &mut self._conversation {
            conversation.state_failed(error);
            self._notice |= conversation.open;
        }
    }

    fn _state_response(&mut self, id: &str, response: nanika_protocol::ExtensionStateResponse) {
        let result = self._state.receive(id, response);
        // A matching response either completes the request or queues its bounded reconciliation.
        if result.is_some() {
            self._state_deadline = None;
        }
        match result {
            Some(Ok(nanika_extension_chat::SessionStateChange::Loaded)) => {
                for retained in self._retained.values_mut() {
                    if let Some(start) = &mut retained.start
                        && start.restore_saved
                    {
                        if let (Some(saved), Some(selected)) =
                            (&self._state.saved, &retained.selected)
                            && saved.matches(
                                selected.provider,
                                &selected.executable,
                                &selected.data_root
                            )
                        {
                            start.initial = Some(saved.session.clone());
                            retained.conversation.context.directory =
                                Some(saved.session.directory.clone());
                            retained.selected = Some(saved.clone());
                        }
                        start.restore_saved = false;
                    }
                }
                if let (Some(saved), Some(selected)) = (&self._state.saved, &mut self._selected)
                    && self._waiting_for_state
                    && !self._ignore_saved_selection
                    && saved.matches(selected.provider, &selected.executable, &selected.data_root)
                {
                    self._initial_session = Some(saved.session.clone());
                    selected.session = saved.session.clone();
                }
                if let (Some(selected), Some(conversation)) =
                    (&self._selected, &mut self._conversation)
                {
                    if selected.session.directory.as_os_str().is_empty() {
                        self._session_start = None;
                        self._worker_running = false;
                        conversation.context.directory = None;
                        conversation.choose_directory();
                        self._notice |= conversation.open;
                    } else {
                        conversation.context.directory = Some(selected.session.directory.clone());
                    }
                }
                self._waiting_for_state = false;
                if std::mem::take(&mut self._remember_provider)
                    && let Err(error) = self._state.select_provider(self.provider())
                {
                    self._state_failed(error);
                }
            }
            Some(Ok(nanika_extension_chat::SessionStateChange::Saved)) => {}
            Some(Err(error)) => self._state_failed(&error),
            None => {}
        }
    }

    fn _admitted_executable(
        &self,
        provider: nanika_extension_chat::Provider
    ) -> Option<nanika_platform::ResolvedExecutable> {
        provider.adapter().ok()?;
        let enabled = self._configuration.as_ref().is_some_and(|configuration| {
            configuration
                .providers
                .iter()
                .any(|settings| settings.provider == provider && settings.enabled)
        });
        if !enabled {
            return None;
        }
        self._providers
            .installations
            .iter()
            .find(|item| {
                item.provider == provider
                    && matches!(
                        item.detection,
                        nanika_extension_chat::ProviderDetection::Detected { .. }
                    )
            })
            .and_then(|item| item.executable.clone())
    }

    fn _connect_provider(
        &mut self,
        provider: nanika_extension_chat::Provider
    ) -> Result<(), ProtocolError> {
        let unavailable = || {
            ProtocolError::new(
                "provider_unavailable",
                nanika_protocol::message("error-conversation-provider-unavailable", [])
            )
        };
        let selected_provider = provider;
        let adapter = provider.adapter().map_err(|_| unavailable())?;
        let settings = self
            ._configuration
            .as_ref()
            .and_then(|configuration| {
                configuration
                    .providers
                    .iter()
                    .find(|provider| provider.provider == selected_provider && provider.enabled)
            })
            .cloned()
            .ok_or_else(unavailable)?;
        let executable = self
            ._admitted_executable(provider)
            .ok_or_else(unavailable)?;
        let data_root = adapter.data_root().map_err(|_| unavailable())?;
        // Resolve every replacement prerequisite before retiring the current worker or selection.
        // Read saved state before requiring a new-session directory.
        let directory = self
            ._configuration
            .as_ref()
            .and_then(|config| config.directory.clone())
            .unwrap_or_default();
        let detached = self._worker_running
            && self
                ._conversation
                .as_ref()
                .is_some_and(|view| view.has_background_work());
        let detached_replacement = if detached {
            self._next_owner += 1;
            let owner = self._next_owner;
            let previous_open = self._conversation.as_ref().is_some_and(|view| view.open);
            let mut replacement = self
                ._conversation
                .as_ref()
                .map(|view| view.fresh_draft(directory.clone(), owner));
            if let (Some(current), Some(draft)) =
                (self._conversation.as_mut(), replacement.as_mut())
            {
                current.transfer_history(draft);
                draft.open = previous_open;
            }
            self._park_current();
            self._active_owner = owner;
            self._worker_running = false;
            replacement
        } else {
            None
        };
        self._restarting = self._session_executable.is_some() && self._worker_running;
        self._close_requested = self._restarting;
        self._history_close_requested = true;
        self._connection_settings = Some(settings);
        self._initial_session = None;
        self._selected = Some(nanika_extension_chat::SavedProviderSession {
            provider,
            executable: executable.candidate.canonical_path.clone(),
            data_root,
            session: nanika_extension_chat::session::SessionLocator {
                session_id: String::new(),
                directory: directory.clone()
            }
        });
        self._session_executable = Some(executable.clone());
        self._session_start = Some((executable, directory));
        self._waiting_for_state =
            !detached && !self._ignore_saved_selection && !self._state.loaded();
        if !detached
            && !self._ignore_saved_selection
            && self._state.loaded()
            && let (Some(saved), Some(selected)) = (&self._state.saved, &mut self._selected)
            && saved.matches(selected.provider, &selected.executable, &selected.data_root)
        {
            self._initial_session = Some(saved.session.clone());
            selected.session = saved.session.clone();
        }
        if let Some(replacement) = detached_replacement {
            self._conversation = Some(replacement);
        }
        let conversation = self._conversation.get_or_insert_with(Default::default);
        // Retain mounted input authority and confirmed presentation until replacement succeeds.
        // Returning through the provider route would discard the user's unsent draft.
        conversation.provider = provider;
        conversation.connection_changed = false;
        conversation.reconnecting();
        let state_result = if detached {
            self._state.clear_selection()
        } else if !self._state.loaded() && !self._state.pending() {
            self._state.read()
        } else {
            Ok(())
        };
        if let Err(error) = state_result {
            self._state_failed(error);
        }
        Ok(())
    }

    fn _open_provider(
        &mut self,
        provider: nanika_extension_chat::Provider,
        request_id: String,
        generation: u64,
        revision: u64
    ) -> Message {
        let changed = self._conversation.as_ref().is_some_and(|conversation| {
            conversation.connection_changed || conversation.provider != provider
        });
        if (self._conversation.is_none() || changed)
            && let Err(error) = self._connect_provider(provider)
        {
            return Message::Error {
                request_id: Some(request_id),
                error
            };
        }
        if self._state.pending() {
            self._remember_provider = true;
        } else if let Err(error) = self._state.select_provider(provider) {
            self._state_failed(error);
        }
        let conversation = self._conversation.as_mut().unwrap();
        conversation.reopen();
        let effect = if self._providers_from_conversation {
            nanika_protocol::NavigationEffect::Pop
        } else {
            nanika_protocol::NavigationEffect::Push {
                view_id: "conversation".into(),
                revision: conversation.revision,
                view: Box::new(conversation.publication())
            }
        };
        Message::ViewUpdated {
            request_id,
            generation,
            view_id: if self._providers_from_conversation {
                "provider-switch"
            } else {
                "providers"
            }
            .into(),
            revision,
            effect,
            view: None
        }
    }

    fn _conversation_event(
        &mut self,
        request_id: String,
        generation: u64,
        revision: u64,
        view_id: &str,
        event: nanika_protocol::ViewEvent
    ) -> Option<Message> {
        let Some(conversation) = self
            ._conversation
            .as_mut()
            .filter(|view| view.open && revision > 0 && revision <= view.revision)
        else {
            return Some(_error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            ));
        };
        let child_before = conversation.child_view();
        let result = conversation.view_event(event);
        let switch_provider = std::mem::take(&mut conversation.switch_provider);
        let use_default_directory = std::mem::take(&mut conversation.use_default_directory);
        let retry_connection = std::mem::take(&mut conversation.retry_connection);
        if result.is_ok() && switch_provider {
            self._providers.open = true;
            self._providers_from_conversation = true;
            self._begin_scan();
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: "conversation".into(),
                revision,
                effect: nanika_protocol::NavigationEffect::Push {
                    view_id: "provider-switch".into(),
                    revision: self._providers.revision,
                    view: Box::new(self._providers.publication())
                },
                view: None
            });
        }
        if use_default_directory {
            let started = match crate::default_directory::create(&std::env::temp_dir()) {
                Ok(directory) => {
                    self._start_directory(directory);
                    true
                }
                Err(error) => {
                    self._conversation.as_mut().unwrap().disconnected(&format!(
                        "A temporary working directory could not be created: {error}"
                    ));
                    false
                }
            };
            let conversation = self._conversation.as_ref().unwrap();
            let effect = if started && self._providers_root_open {
                nanika_protocol::NavigationEffect::Promote {
                    view_id: "conversation".into()
                }
            } else {
                nanika_protocol::NavigationEffect::None
            };
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: "conversation".into(),
                revision: conversation.revision,
                effect,
                view: Some(conversation.publication_for(view_id))
            });
        }
        if retry_connection && self._session_executable.is_none() {
            conversation.discovering();
            self._entry_connecting = true;
            self._begin_scan();
            let conversation = self._conversation.as_ref().unwrap();
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: "conversation".into(),
                revision: conversation.revision,
                effect: nanika_protocol::NavigationEffect::None,
                view: Some(conversation.publication_for(view_id))
            });
        }
        if retry_connection && conversation.connection_changed {
            if self._providers_dirty {
                conversation.discovering();
                self._entry_connecting = true;
                self._begin_scan();
            } else if let Err(error) = self._connect_provider(self.provider()) {
                self._conversation
                    .as_mut()
                    .unwrap()
                    .reconnect_failed(error.message);
            }
            let conversation = self._conversation.as_ref().unwrap();
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: "conversation".into(),
                revision: conversation.revision,
                effect: nanika_protocol::NavigationEffect::None,
                view: Some(conversation.publication_for(view_id))
            });
        }
        if retry_connection && let Some(selected) = &self._selected {
            let locator =
                (!selected.session.session_id.is_empty()).then(|| selected.session.clone());
            if let Some(executable) = self._session_executable.clone() {
                let directory = if !selected.session.directory.as_os_str().is_empty() {
                    Some(selected.session.directory.clone())
                } else {
                    self._configuration
                        .as_ref()
                        .and_then(|config| config.directory.clone())
                };
                let Some(directory) = directory else {
                    conversation.choose_directory();
                    self._notice |= conversation.open;
                    return Some(Message::ViewUpdated {
                        request_id,
                        generation,
                        view_id: "conversation".into(),
                        revision: conversation.revision,
                        effect: nanika_protocol::NavigationEffect::None,
                        view: Some(conversation.publication_for(view_id))
                    });
                };
                if self._worker_running {
                    self._restarting = true;
                    self._close_requested = true;
                }
                self._initial_session = locator;
                self._session_start = Some((executable, directory));
                conversation.reconnecting();
            }
        }
        if std::mem::take(&mut conversation.retry_state)
            && let Err(error) = self._state.retry()
        {
            conversation.state_failed(error);
        }
        if result.is_ok()
            && view_id == "conversation"
            && child_before.is_none()
            && let Some(child) = conversation.child_view()
        {
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: view_id.into(),
                revision: conversation.revision,
                effect: nanika_protocol::NavigationEffect::Push {
                    view_id: child.into(),
                    revision: conversation.revision,
                    view: Box::new(conversation.publication_for(child))
                },
                view: Some(conversation.publication_for("conversation"))
            });
        }
        if result.is_ok() && child_before == Some(view_id) && conversation.child_view().is_none() {
            let effect = if view_id == "history" {
                nanika_protocol::NavigationEffect::Promote {
                    view_id: "conversation".into()
                }
            } else {
                nanika_protocol::NavigationEffect::Pop
            };
            return Some(Message::ViewUpdated {
                request_id,
                generation,
                view_id: view_id.into(),
                revision,
                effect,
                view: None
            });
        }
        Some(if result.is_ok() {
            Message::ViewUpdated {
                request_id,
                generation,
                view_id: view_id.into(),
                revision: conversation.revision,
                effect: nanika_protocol::NavigationEffect::None,
                view: Some(conversation.publication_for(view_id))
            }
        } else {
            _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            )
        })
    }

    fn _provider_route_open(&self, view_id: &str) -> bool {
        match view_id {
            "providers" => self._providers_root_open,
            "provider-switch" => self._providers_from_conversation,
            _ => false
        }
    }

    fn _begin_scan(&mut self) {
        self._scan_requested = true;
        self._ticket = None;
        self._providers.scanning = true;
        self._providers.failure = false;
        self._replace_collection();
        self._advance();
    }

    fn _start_directory(&mut self, directory: std::path::PathBuf) {
        let Some(executable) = self._session_executable.clone() else {
            return;
        };
        let Some(selected) = &mut self._selected else {
            return;
        };
        // This transition is only for initial setup after the saved selection was read.
        // Confirmed native sessions keep their own directory during ordinary settings edits.
        if !self._conversation.as_ref().is_some_and(|conversation| {
            conversation.needs_directory() && !conversation.connection_changed
        }) {
            return;
        }
        selected.session.directory = directory.clone();
        self._session_start = Some((executable, directory.clone()));
        let conversation = self._conversation.as_mut().unwrap();
        conversation.context.directory = Some(directory);
        conversation.reconnecting();
        self._notice |= conversation.open;
    }

    fn _replace_collection(&mut self) {
        self._providers.collection = self
            ._providers
            .collection
            .checked_add(1)
            .expect("provider collection exhausted");
    }

    fn _advance(&mut self) {
        self._providers.revision = self
            ._providers
            .revision
            .checked_add(1)
            .expect("provider revision exhausted");
    }

    fn _event(&mut self, event: nanika_protocol::ViewEvent) -> bool {
        use nanika_protocol::ViewEvent;
        let nanika_protocol::View::List { list } = self._providers.publication() else {
            return false;
        };
        match event {
            ViewEvent::Invalidated | ViewEvent::Resumed => true,
            ViewEvent::SearchChanged { text, .. }
                if nanika_protocol::validate_view_search_text(&text).is_ok() =>
            {
                self._providers.query = text;
                self._replace_collection();
                true
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } if collection_id == list.collection_id => {
                let Some(item) = list.sections[0].items.get(index) else {
                    return false;
                };
                self._providers.selected = Some(item.id.clone());
                true
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            } => {
                collection_id == list.collection_id
                    && (offset < list.total() || (offset == 0 && list.total() == 0))
                    && count.get() > 0
            }
            ViewEvent::ActionInvoked {
                action_id,
                item_id: Some(item_id),
                invocation
            } if action_id == "refresh" => {
                if !list.item(&item_id).is_some_and(|item| {
                    item.actions.iter().any(|action| {
                        action.id == action_id && action.allows_invocation(invocation)
                    })
                }) {
                    return false;
                }
                self._begin_scan();
                true
            }
            _ => false
        }
    }
}

fn _request_id(message: &Message) -> Option<String> {
    match message {
        Message::Initialize { request_id, .. }
        | Message::ConfigurationChanged { request_id, .. }
        | Message::Refresh { request_id, .. }
        | Message::Invoke { request_id, .. }
        | Message::Query { request_id, .. }
        | Message::CatalogRead { request_id }
        | Message::ViewEvent { request_id, .. }
        | Message::ViewClose { request_id, .. }
        | Message::TextRead { request_id, .. } => Some(request_id.clone()),
        _ => None
    }
}

fn _error(request_id: Option<String>, code: &str, reference: &str) -> Message {
    Message::Error {
        request_id,
        error: ProtocolError::new(code, nanika_protocol::message(reference, []))
    }
}

#[cfg(test)]
#[path = "../tests/ChatProcess.rs"]
mod tests;
