use std::path::PathBuf;

use nanika_extension_chat::session::{SessionCommand, SessionEvent, SessionLocator};
use nanika_extension_chat::{Provider, SavedProviderSession};
use nanika_protocol::ProtocolError;

use super::ChatProcess;
use crate::chat_conversation::ChatConversation;
use crate::chat_effect::ChatEffect;
use crate::managed_session::{ManagedSession, SessionWorkerState};

impl ChatProcess {
    pub(crate) fn on_session_event(&mut self, owner: u64, event: SessionEvent) {
        let Some(is_active) = self
            ._sessions
            .get(owner)
            .map(|_| self._sessions.active_owner() == Some(owner))
        else {
            return;
        };
        // Drain the old worker's FIFO until its terminal event before admitting its replacement,
        // while still delivering independent HistoryRuntime responses.
        if !matches!(event, SessionEvent::History(_))
            && self
                ._sessions
                .get(owner)
                .is_some_and(ManagedSession::is_restarting)
        {
            return;
        }
        if !is_active {
            let history_ok = matches!(&event, SessionEvent::History(Ok(_)));
            let network_error = event.error_text();
            let mut cached_update = None;
            if let Some(session) = self._sessions.get_mut(owner) {
                if let SessionEvent::Resumable { locator } = &event
                    && locator.validate().is_ok()
                    && session.conversation.native_session() == Some(locator.session_id.as_str())
                    && let Some(selected) = &mut session.selected
                {
                    selected.session = locator.clone();
                }
                session.conversation.receive(event);
                if history_ok {
                    cached_update = session
                        .conversation
                        .recent_history_snapshot()
                        .map(|entries| (session.provider, entries));
                }
                if !session.conversation.has_background_work() && session.is_running() {
                    self._effects.push(ChatEffect::CloseSession { owner });
                    session.worker_state = SessionWorkerState::Retiring;
                }
            }
            if let Some((provider, entries)) = cached_update {
                if entries.is_empty() {
                    self._recent_cache.remove(&provider);
                } else {
                    self._recent_cache.insert(provider, entries);
                }
            }
            self._maybe_diagnose_proxy(owner, network_error);
            self._flush(None);
            return;
        }

        if let SessionEvent::Draft { .. } = &event {
            if let Some(session) = self._sessions.get_mut(owner)
                && let Some(selected) = &mut session.selected
            {
                selected.session.session_id.clear();
            }
            if self._state.saved.is_some()
                && let Err(error) = self._state.clear_selection()
            {
                self._state_failed(error);
            }
        }

        let native_id = match &event {
            SessionEvent::Created(_, directory, _) => {
                // Publish immediately so first-turn deltas cannot race the state write.
                // Keep Created's ephemeral ID out of `selected.session.session_id` until Resumable.
                if let Some(session) = self._sessions.get_mut(owner)
                    && let Some(selected) = &mut session.selected
                {
                    selected.session.directory = directory.clone();
                }
                None
            }
            SessionEvent::Resumable { locator } => {
                let matches_active = locator.validate().is_ok()
                    && self
                        ._sessions
                        .get(owner)
                        .and_then(|session| session.conversation.native_session())
                        == Some(locator.session_id.as_str());
                matches_active.then(|| (locator.session_id.clone(), locator.directory.clone()))
            }
            SessionEvent::CreationIncomplete { locator, .. } => {
                if let Some(session) = self._sessions.get_mut(owner)
                    && let Some(selected) = &mut session.selected
                {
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

        if let Some((id, directory)) = native_id {
            let saved = self._sessions.get_mut(owner).and_then(|session| {
                let selected = session.selected.as_mut()?;
                selected.session.session_id = id;
                selected.session.directory = directory;
                Some(selected.clone())
            });
            if let Some(saved) = saved
                && (self._state.pending() || self._state.saved.as_ref() != Some(&saved))
                && let Err(error) = self._state.save(saved)
            {
                self._state_failed(error);
            }
        }

        let history_ok = matches!(&event, SessionEvent::History(Ok(_)));
        let network_error = event.error_text();
        let mut cached_update = None;
        if let Some(session) = self._sessions.get_mut(owner) {
            let before = session.conversation.revision();
            session.conversation.receive(event);
            if history_ok {
                cached_update = session
                    .conversation
                    .recent_history_snapshot()
                    .map(|entries| (session.provider, entries));
            }
            self._notice |= (session.conversation.open
                || session.conversation.child_view() == Some("history"))
                && session.conversation.revision() != before;
        }
        if let Some((provider, entries)) = cached_update {
            if entries.is_empty() {
                self._recent_cache.remove(&provider);
            } else {
                self._recent_cache.insert(provider, entries);
            }
        }
        self._maybe_diagnose_proxy(owner, network_error);
        self._sessions.prune_if_unreachable(owner);
        self._apply_active_connection_change();
        self._flush(None);
    }

    pub(crate) fn on_session_closed(&mut self, owner: u64, error: Option<&str>) {
        let is_active = self._sessions.active_owner() == Some(owner);
        let scan_pending = self._catalog.scan_pending();
        let admitted = self._sessions.get(owner).is_some_and(|session| {
            self._catalog
                .admitted_executable(self._configuration.as_ref(), session.provider)
                .is_some()
        });
        let mut diagnose_error = None;
        let retry_connection = {
            let Some(session) = self._sessions.get_mut(owner) else {
                return;
            };
            let previous = std::mem::replace(&mut session.worker_state, SessionWorkerState::Idle);
            match previous {
                SessionWorkerState::Restarting { initial } => {
                    if let Some(error) = error {
                        session.conversation.disconnected(error);
                        if is_active {
                            self._notice |= session.conversation.open;
                        }
                    } else if !session.conversation.connection_changed
                        && session.executable.is_some()
                    {
                        session.worker_state = SessionWorkerState::PendingStart {
                            initial,
                            restore_saved: false
                        };
                    } else if !is_active || (!scan_pending && !admitted) {
                        session.conversation.disconnected(
                            "The agent could not be restarted. Reopen this conversation and try again."
                        );
                        if is_active {
                            self._notice |= session.conversation.open;
                        }
                    }
                }
                SessionWorkerState::Retiring => {
                    if let Some(error) = error {
                        session.conversation.disconnected(error);
                        if is_active {
                            self._notice |= session.conversation.open;
                        }
                    }
                }
                _ => {
                    if is_active || error.is_some() {
                        let message = error.unwrap_or("Provider disconnected.");
                        diagnose_error = Some(message.to_owned());
                        session.conversation.disconnected(message);
                        if is_active {
                            self._notice |= session.conversation.open;
                        }
                    }
                }
            }
            is_active && session.conversation.connection_changed
        };
        self._maybe_diagnose_proxy(owner, diagnose_error);
        self._sessions.prune_if_unreachable(owner);
        if retry_connection {
            self._apply_active_connection_change();
        }
        self._flush(None);
    }

    pub(crate) fn requeue_command(&mut self, owner: u64, command: SessionCommand) {
        if let Some(session) = self._sessions.get_mut(owner) {
            session.conversation.commands.push_front(command);
        }
    }

    pub(crate) fn command_failed(&mut self, owner: u64, command: SessionCommand, error: &str) {
        let is_active = self._sessions.active_owner() == Some(owner);
        let Some(session) = self._sessions.get_mut(owner) else {
            return;
        };
        if is_active && matches!(command, SessionCommand::Stop) {
            session.conversation.stop_failed(error);
        } else {
            session.conversation.command_failed(command, error);
        }
        if is_active {
            self._notice |= session.conversation.open;
        }
        self._sessions.prune_if_unreachable(owner);
        self._flush(None);
    }

    pub(super) fn _apply_active_connection_change(&mut self) {
        let Some(owner) = self._sessions.active_owner() else {
            return;
        };
        let Some((provider, can_restart)) = self._sessions.get(owner).map(|session| {
            (
                session.provider,
                session.conversation.connection_changed
                    && !session.conversation.has_worker_in_flight_work()
                    && !session.conversation.needs_directory()
                    && !self._catalog.scan_pending()
                    && !session.is_restarting()
            )
        }) else {
            return;
        };
        if !can_restart {
            return;
        }
        if self
            ._catalog
            .admitted_executable(self._configuration.as_ref(), provider)
            .is_none()
        {
            if let Some(session) = self._sessions.get_mut(owner) {
                let disconnect = match &session.worker_state {
                    SessionWorkerState::Running => {
                        self._effects.push(ChatEffect::CloseSession { owner });
                        session.worker_state = SessionWorkerState::Retiring;
                        true
                    }
                    SessionWorkerState::PendingStart { .. } => {
                        session.worker_state = SessionWorkerState::Idle;
                        true
                    }
                    SessionWorkerState::Retiring => true,
                    _ => session.conversation.has_background_work()
                };
                if disconnect {
                    session
                        .conversation
                        .disconnected(crate::chat_process::CLI_UNAVAILABLE_MESSAGE);
                    self._notice |= session.conversation.open;
                }
            }
            return;
        }
        if self._connect_provider(provider).is_ok() {
            self._notice |= self
                ._sessions
                .active()
                .is_some_and(|session| session.conversation.open);
        }
    }

    pub(super) fn _dispatch_active_commands(&mut self) {
        loop {
            let Some(owner) = self._sessions.active_owner() else {
                return;
            };
            let Some(command) = self._pop_next_active_command(owner) else {
                return;
            };
            match command {
                SessionCommand::New => {
                    self._handle_new_command(owner);
                }
                SessionCommand::Load { session, directory } => {
                    self._handle_load_command(owner, session, directory);
                }
                command @ SessionCommand::History { .. } => {
                    self._effects
                        .push(ChatEffect::RequestHistory { owner, command });
                }
                command => {
                    enum Route {
                        Send,
                        ScanAndRequeue,
                        Requeue,
                        ReconnectAndRequeue(Provider),
                        Unavailable
                    }
                    let enabled = self._sessions.get(owner).is_some_and(|session| {
                        self._catalog.is_configured_and_admitted(
                            self._configuration.as_ref(),
                            session.provider
                        )
                    });
                    let dirty = self._catalog.is_dirty() && enabled;
                    let admitted = self._sessions.get(owner).is_some_and(|session| {
                        self._catalog
                            .admitted_executable(self._configuration.as_ref(), session.provider)
                            .is_some()
                    });
                    let route = {
                        let Some(session) = self._sessions.get_mut(owner) else {
                            continue;
                        };
                        let queued_prompts = session
                            .conversation
                            .commands
                            .iter()
                            .filter(|queued| matches!(queued, SessionCommand::Prompt { .. }))
                            .count();
                        let has_prior_turn = match &command {
                            SessionCommand::Prompt { .. } => {
                                session.conversation.active_prompt_count() > queued_prompts + 1
                            }
                            _ => session.conversation.active_prompt_count() > queued_prompts
                        };
                        if session.conversation.connection_changed
                            && !matches!(command, SessionCommand::Stop)
                        {
                            if has_prior_turn {
                                if !dirty && !admitted {
                                    session.conversation.command_failed(
                                        command,
                                        crate::chat_process::CLI_UNAVAILABLE_MESSAGE
                                    );
                                    self._notice |= session.conversation.open;
                                    Route::Unavailable
                                } else {
                                    session.conversation.commands.push_front(command);
                                    Route::Requeue
                                }
                            } else if dirty {
                                session.conversation.commands.push_front(command);
                                Route::ScanAndRequeue
                            } else if admitted {
                                session.conversation.commands.push_front(command);
                                Route::ReconnectAndRequeue(session.provider)
                            } else {
                                if session.is_running() {
                                    self._effects.push(ChatEffect::CloseSession { owner });
                                    session.worker_state = SessionWorkerState::Retiring;
                                }
                                session.conversation.command_failed(
                                    command,
                                    crate::chat_process::CLI_UNAVAILABLE_MESSAGE
                                );
                                self._notice |= session.conversation.open;
                                Route::Unavailable
                            }
                        } else if self._entry_connecting || !session.is_running() {
                            let mut trigger_scan = false;
                            let mut recovery_error = None;
                            if matches!(session.worker_state, SessionWorkerState::Idle) {
                                if session.executable.is_none() {
                                    // Explicit input retries discovery after a launch/discovery failure.
                                    trigger_scan = true;
                                } else {
                                    let resolved_dir = session
                                        .conversation
                                        .context()
                                        .directory
                                        .clone()
                                        .filter(|dir| dir.is_absolute())
                                        .or_else(|| {
                                            session
                                                .selected
                                                .as_ref()
                                                .map(|saved| saved.session.directory.clone())
                                                .filter(|dir| dir.is_absolute())
                                        })
                                        .or_else(|| {
                                            self._configuration
                                                .as_ref()
                                                .and_then(|config| config.directory.clone())
                                                .filter(|dir| dir.is_absolute())
                                        });
                                    let recovered_dir = Self::_resolve_working_directory(
                                        &self._workspace_root,
                                        resolved_dir
                                    );
                                    match recovered_dir {
                                        Ok(dir) => {
                                            session.conversation.context_mut().directory =
                                                Some(dir.clone());
                                            if let Some(selected) = &mut session.selected {
                                                selected.session.directory = dir;
                                            }
                                            session.conversation.reconnecting();
                                            let initial = session.current_resumable_locator();
                                            session.worker_state =
                                                SessionWorkerState::PendingStart {
                                                    initial,
                                                    restore_saved: false
                                                };
                                        }
                                        Err(error) => {
                                            recovery_error = Some(error);
                                        }
                                    }
                                }
                            }
                            if let Some(error) = recovery_error {
                                session.conversation.command_failed(
                                    command,
                                    &format!("A workspace directory could not be created: {error}")
                                );
                                self._notice |= session.conversation.open;
                                Route::Unavailable
                            } else {
                                session.conversation.commands.push_front(command);
                                if trigger_scan {
                                    Route::ScanAndRequeue
                                } else {
                                    Route::Requeue
                                }
                            }
                        } else {
                            self._effects
                                .push(ChatEffect::SendCommand { owner, command });
                            Route::Send
                        }
                    };
                    match route {
                        Route::Send => {}
                        Route::ScanAndRequeue => {
                            self._entry_connecting = true;
                            if !self._catalog.scan_pending() {
                                self._catalog.begin_scan();
                            }
                            return;
                        }
                        Route::ReconnectAndRequeue(provider) => {
                            let _ = self._connect_provider(provider);
                            return;
                        }
                        Route::Requeue | Route::Unavailable => return
                    }
                }
            }
        }
    }

    fn _pop_next_active_command(&mut self, owner: u64) -> Option<SessionCommand> {
        let session = self._sessions.get_mut(owner)?;
        let priority = session
            .conversation
            .commands
            .iter()
            .position(|command| {
                matches!(
                    command,
                    SessionCommand::New
                        | SessionCommand::Load { .. }
                        | SessionCommand::History { .. }
                )
            })
            .or_else(|| {
                session.conversation.connection_changed.then(|| {
                    session
                        .conversation
                        .commands
                        .iter()
                        .position(|command| matches!(command, SessionCommand::Stop))
                })?
            });
        match priority {
            Some(index) => session.conversation.commands.remove(index),
            None => session.conversation.commands.pop_front()
        }
    }

    fn _handle_new_command(&mut self, previous_owner: u64) {
        let new_owner = self._sessions.allocate_owner();
        let resolved_directory = Self::_resolve_working_directory(
            &self._workspace_root,
            self._configuration
                .as_ref()
                .and_then(|config| config.directory.clone())
        );
        let (
            provider,
            replacement,
            executable,
            connection_settings,
            mut selected,
            connection_changed
        ) = {
            let Some(current) = self._sessions.get(previous_owner) else {
                return;
            };
            let replacement = current
                .conversation
                .last_operation_submission()
                .map(|submission_id| (submission_id, current.conversation.binding().to_owned()));
            (
                current.provider,
                replacement,
                current.executable.clone(),
                current.connection_settings.clone(),
                current.selected.clone(),
                current.conversation.connection_changed
            )
        };
        let (directory, creation_error) = match resolved_directory {
            Ok(directory) => (directory, None),
            Err(error) => (PathBuf::new(), Some(error))
        };
        let mut draft = {
            let Some(current) = self._sessions.get(previous_owner) else {
                return;
            };
            current
                .conversation
                .fresh_draft(directory.clone(), new_owner)
        };
        draft.connection_changed = connection_changed;
        if let Some((submission_id, previous_binding)) = replacement {
            draft.acknowledge_replacement(submission_id, previous_binding);
        }
        if let Some(error) = creation_error {
            draft.disconnected(&format!(
                "A workspace directory could not be created: {error}"
            ));
        }
        if let Some(saved) = &mut selected {
            saved.session.session_id.clear();
            saved.session.directory = directory;
        }
        self._ignore_saved_selection = true;
        self._sessions.replace_active(
            previous_owner,
            new_owner,
            ManagedSession {
                provider,
                conversation: draft,
                selected,
                executable,
                connection_settings,
                worker_state: SessionWorkerState::Idle
            },
            &mut self._effects
        );
        if let Err(error) = self._state.clear_selection() {
            self._state_failed(error);
        }
        self._notice = true;
    }

    fn _handle_load_command(
        &mut self,
        previous_owner: u64,
        session_id: String,
        directory: PathBuf
    ) {
        let Some((active_provider, active_revision, active_executable, loading_title)) =
            self._sessions.get(previous_owner).map(|session| {
                (
                    session.provider,
                    session.conversation.revision(),
                    session.executable.clone(),
                    session.conversation.loading_title().to_owned()
                )
            })
        else {
            return;
        };

        if self
            ._sessions
            .get(previous_owner)
            .and_then(|session| session.conversation.native_session())
            == Some(session_id.as_str())
        {
            if let Some(session) = self._sessions.get_mut(previous_owner) {
                session.conversation.close_history();
                self._notice = true;
            }
            return;
        }

        // Only reuse parked sessions belonging to the same provider; never cross provider boundaries.
        let parked_owner = self._sessions.find_parked_by_native_session(
            previous_owner,
            active_provider,
            &session_id
        );

        if let Some(target_owner) = parked_owner {
            let missing_prerequisite = {
                let Some(target) = self._sessions.get(target_owner) else {
                    return;
                };
                match &target.worker_state {
                    SessionWorkerState::PendingStart { .. } | SessionWorkerState::Retiring => {
                        let admitted = self
                            ._catalog
                            .admitted_executable(self._configuration.as_ref(), target.provider);
                        admitted
                            .as_ref()
                            .or(target.executable.as_ref())
                            .or(active_executable.as_ref())
                            .is_none()
                            || target.conversation.context().directory.is_none()
                    }
                    _ => false
                }
            };
            if missing_prerequisite {
                if let Some(active) = self._sessions.get_mut(previous_owner) {
                    let message = "The selected CLI or working directory is unavailable. Switch agent or check Chat settings.";
                    if active.conversation.needs_directory() {
                        active.conversation.disconnected(message);
                    } else {
                        active.conversation.command_failed(
                            SessionCommand::Load {
                                session: session_id,
                                directory
                            },
                            message
                        );
                    }
                    self._notice = true;
                }
                return;
            }

            self._ignore_saved_selection = true;
            self._sessions.activate_parked(
                previous_owner,
                target_owner,
                active_revision,
                &mut self._effects
            );

            let admitted = self._sessions.get(target_owner).and_then(|t| {
                self._catalog
                    .admitted_executable(self._configuration.as_ref(), t.provider)
            });
            let configured = self._sessions.get(target_owner).and_then(|t| {
                self._configuration
                    .as_ref()
                    .and_then(|config| config.resolved_provider_settings(t.provider))
            });
            let target = self._sessions.get_mut(target_owner).unwrap();
            if matches!(
                target.worker_state,
                SessionWorkerState::PendingStart { .. } | SessionWorkerState::Retiring
            ) {
                let executable = admitted
                    .or_else(|| target.executable.clone())
                    .or(active_executable)
                    .expect("checked missing_prerequisite above");
                let was_retiring = matches!(target.worker_state, SessionWorkerState::Retiring);
                target.apply_resolved_executable(executable, configured);
                if was_retiring {
                    let initial = target.current_resumable_locator();
                    target.worker_state = SessionWorkerState::Restarting { initial };
                }
            }
            target.conversation.close_history();
            target.conversation.reopen();
            let saved_to_persist = target
                .selected
                .clone()
                .filter(|saved| !saved.session.session_id.is_empty());
            self._notice = true;
            if let Some(saved) = saved_to_persist
                && let Err(error) = self._state.save(saved)
            {
                self._state_failed(error);
            }
            return;
        }

        let executable = self
            ._catalog
            .admitted_executable(self._configuration.as_ref(), active_provider)
            .or(active_executable);
        let Some(executable) = executable else {
            if let Some(active) = self._sessions.get_mut(previous_owner) {
                let message = crate::chat_process::CLI_UNAVAILABLE_MESSAGE;
                if active.conversation.needs_directory() {
                    active.conversation.disconnected(message);
                } else {
                    active.conversation.command_failed(
                        SessionCommand::Load {
                            session: session_id,
                            directory
                        },
                        message
                    );
                }
                self._notice = true;
            }
            return;
        };
        if directory.as_os_str().is_empty() || !directory.is_absolute() {
            if let Some(active) = self._sessions.get_mut(previous_owner) {
                let message = "The conversation's working folder is unavailable.";
                if active.conversation.needs_directory() {
                    active.conversation.disconnected(message);
                } else {
                    active.conversation.command_failed(
                        SessionCommand::Load {
                            session: session_id,
                            directory
                        },
                        message
                    );
                }
                self._notice = true;
            }
            return;
        }

        let new_owner = self._sessions.allocate_owner();
        let locator = SessionLocator {
            session_id,
            directory: directory.clone()
        };
        let mut view = {
            let Some(current) = self._sessions.get(previous_owner) else {
                return;
            };
            current.conversation.fresh_draft(directory, new_owner)
        };
        view.connection_changed = false;
        view.set_loading_title(loading_title);
        view.reconnecting();
        let connection_settings = self
            ._configuration
            .as_ref()
            .and_then(|config| config.resolved_provider_settings(active_provider))
            .or_else(|| {
                self._sessions
                    .get(previous_owner)
                    .and_then(|session| session.connection_settings.clone())
            });
        let mut selected = self
            ._sessions
            .get(previous_owner)
            .and_then(|session| session.selected.clone());
        if let Some(saved) = &mut selected {
            saved.executable = executable.candidate.canonical_path.clone();
            saved.session = locator.clone();
        }
        self._ignore_saved_selection = true;
        self._sessions.replace_active(
            previous_owner,
            new_owner,
            ManagedSession {
                provider: active_provider,
                conversation: view,
                selected,
                executable: Some(executable),
                connection_settings,
                worker_state: SessionWorkerState::PendingStart {
                    initial: Some(locator),
                    restore_saved: false
                }
            },
            &mut self._effects
        );
        self._notice = true;
    }

    pub(super) fn _emit_session_starts(&mut self) {
        if !self._sessions.has_ready_pending_start() {
            return;
        }
        for owner in self._sessions.owners() {
            let is_active = self._sessions.active_owner() == Some(owner);
            let (provider, executable, initial, directory) = {
                let Some(session) = self._sessions.get(owner) else {
                    continue;
                };
                if is_active && session.conversation.connection_changed {
                    continue;
                }
                let SessionWorkerState::PendingStart {
                    initial,
                    restore_saved
                } = &session.worker_state
                else {
                    continue;
                };
                if *restore_saved {
                    continue;
                }
                let executable = session.executable.clone().or_else(|| {
                    self._catalog
                        .admitted_executable(self._configuration.as_ref(), session.provider)
                });
                let directory = initial
                    .as_ref()
                    .map(|locator| locator.directory.clone())
                    .or_else(|| session.conversation.context().directory.clone())
                    .or_else(|| {
                        session
                            .selected
                            .as_ref()
                            .map(|selected| selected.session.directory.clone())
                            .filter(|dir| !dir.as_os_str().is_empty())
                    })
                    .or_else(|| {
                        if is_active {
                            None
                        } else {
                            self._state
                                .saved
                                .as_ref()
                                .filter(|saved| {
                                    session.selected.as_ref().is_some_and(|selected| {
                                        saved.matches(
                                            selected.provider,
                                            &selected.executable,
                                            &selected.data_root
                                        )
                                    })
                                })
                                .map(|saved| saved.session.directory.clone())
                                .filter(|dir| !dir.as_os_str().is_empty())
                        }
                    })
                    .or_else(|| {
                        self._configuration
                            .as_ref()
                            .and_then(|config| config.directory.clone())
                            .filter(|dir| !dir.as_os_str().is_empty())
                    });
                (session.provider, executable, initial.clone(), directory)
            };

            let Some(executable) = executable else {
                if !self._catalog.scan_pending()
                    && let Some(session) = self._sessions.get_mut(owner)
                {
                    session.worker_state = SessionWorkerState::Idle;
                    session.conversation.disconnected(if is_active {
                        crate::chat_process::CLI_UNAVAILABLE_MESSAGE
                    } else {
                        "The agent could not be started. Reopen this conversation and try again."
                    });
                    if is_active {
                        self._notice |= session.conversation.open;
                    } else {
                        self._sessions.prune_if_unreachable(owner);
                    }
                }
                continue;
            };

            let Some(directory) = directory.filter(|dir| !dir.as_os_str().is_empty()) else {
                let cached = self._recent_cache.get(&provider).cloned();
                if let Some(session) = self._sessions.get_mut(owner) {
                    session.worker_state = SessionWorkerState::Idle;
                    if is_active {
                        session.conversation.choose_directory();
                        if let Some(entries) = cached {
                            session.conversation.seed_recent_history(entries);
                        }
                        self._notice |= session.conversation.open;
                    } else {
                        session
                            .conversation
                            .disconnected("Choose a working directory before starting this agent.");
                        self._sessions.prune_if_unreachable(owner);
                    }
                }
                continue;
            };

            let latest_settings = self
                ._configuration
                .as_ref()
                .and_then(|config| config.resolved_provider_settings(provider));
            if let Some(session) = self._sessions.get_mut(owner) {
                session.apply_resolved_executable(executable.clone(), latest_settings);
                session.worker_state = SessionWorkerState::Running;
                if is_active {
                    session.conversation.state_pending();
                }
                let launch_dir = initial
                    .as_ref()
                    .map(|locator| locator.directory.clone())
                    .unwrap_or(directory);
                if session.conversation.context().directory.is_none() {
                    session.conversation.context_mut().directory = Some(launch_dir.clone());
                }
                let proxy = session
                    .connection_settings
                    .as_ref()
                    .and_then(|settings| settings.proxy.clone());
                self._effects.push(ChatEffect::StartSession {
                    owner,
                    provider,
                    executable,
                    proxy,
                    directory: launch_dir,
                    initial
                });
            }
        }
    }

    pub(super) fn _emit_running_commands(&mut self) {
        let active = self._sessions.active_owner();
        for (&owner, session) in self._sessions.values_mut() {
            let is_active = active == Some(owner);
            loop {
                if is_active {
                    let read_only_index = session
                        .conversation
                        .commands
                        .iter()
                        .position(SessionCommand::is_read_only);
                    if let Some(index) = read_only_index
                        && let Some(command) = session.conversation.commands.remove(index)
                    {
                        self._effects
                            .push(ChatEffect::RequestHistory { owner, command });
                        continue;
                    }
                }
                if !session.is_running() || (is_active && self._entry_connecting) {
                    break;
                }
                let command = if session.conversation.connection_changed {
                    let Some(index) = session
                        .conversation
                        .commands
                        .iter()
                        .position(|command| matches!(command, SessionCommand::Stop))
                    else {
                        break;
                    };
                    session.conversation.commands.remove(index)
                } else {
                    session.conversation.commands.pop_front()
                };
                let Some(command) = command else {
                    break;
                };
                if command.is_read_only() {
                    self._effects
                        .push(ChatEffect::RequestHistory { owner, command });
                } else {
                    self._effects
                        .push(ChatEffect::SendCommand { owner, command });
                }
            }
        }
    }

    pub(super) fn _connect_provider(&mut self, provider: Provider) -> Result<(), ProtocolError> {
        let unavailable = || {
            ProtocolError::new(
                "provider_unavailable",
                nanika_protocol::message("error-conversation-provider-unavailable", [])
            )
        };
        let adapter = provider.adapter();
        let capabilities = adapter.capabilities();
        let settings = self
            ._configuration
            .as_ref()
            .and_then(|configuration| configuration.resolved_provider_settings(provider))
            .ok_or_else(unavailable)?;
        let executable = self
            ._catalog
            .admitted_executable(self._configuration.as_ref(), provider)
            .ok_or_else(unavailable)?;
        let data_root = adapter.data_root().map_err(|_| unavailable())?;

        // Resolve every replacement prerequisite before retiring the current worker or selection.
        // Read saved state before requiring a new-session directory.
        let directory = self
            ._configuration
            .as_ref()
            .and_then(|config| config.directory.clone())
            .unwrap_or_default();
        let mut selected = SavedProviderSession {
            provider,
            executable: executable.candidate.canonical_path.clone(),
            data_root,
            session: SessionLocator {
                session_id: String::new(),
                directory: directory.clone()
            }
        };

        let same_provider = self
            ._sessions
            .active()
            .is_some_and(|session| session.provider == provider);

        if same_provider {
            let active_owner = self._sessions.active_owner().unwrap();
            let detached = self._sessions.get(active_owner).is_some_and(|session| {
                session.is_running() && session.conversation.has_worker_in_flight_work()
            });
            if detached {
                let new_owner = self._sessions.allocate_owner();
                let previous_open = self._sessions.get(active_owner).unwrap().conversation.open;
                let (draft_dir, creation_error) = match Self::_resolve_working_directory(
                    &self._workspace_root,
                    (!directory.as_os_str().is_empty()).then_some(directory)
                ) {
                    Ok(dir) => (dir, None),
                    Err(error) => (PathBuf::new(), Some(error))
                };
                selected.session.directory = draft_dir.clone();
                let mut draft = self
                    ._sessions
                    .get(active_owner)
                    .unwrap()
                    .conversation
                    .fresh_draft(draft_dir, new_owner);
                draft.open = previous_open;
                draft.connection_changed = false;
                let worker_state = if let Some(error) = creation_error {
                    draft.disconnected(&format!(
                        "A workspace directory could not be created: {error}"
                    ));
                    SessionWorkerState::Idle
                } else {
                    draft.reconnecting();
                    SessionWorkerState::PendingStart {
                        initial: None,
                        restore_saved: false
                    }
                };
                self._ignore_saved_selection = true;
                self._sessions.replace_active(
                    active_owner,
                    new_owner,
                    ManagedSession {
                        provider,
                        conversation: draft,
                        selected: Some(selected),
                        executable: Some(executable),
                        connection_settings: Some(settings),
                        worker_state
                    },
                    &mut self._effects
                );
                self._close_history_requested = true;
                if let Err(error) = self._state.clear_selection() {
                    self._state_failed(error);
                }
                return Ok(());
            }

            let mut initial = None;
            if !self._ignore_saved_selection
                && self._state.loaded()
                && let Some(saved) = &self._state.saved
                && saved.matches(selected.provider, &selected.executable, &selected.data_root)
            {
                initial = Some(saved.session.clone());
                selected.session = saved.session.clone();
            }
            if initial.is_none()
                && let Some(active_session) = self._sessions.get(active_owner)
                && let Some(locator) = active_session.resumable_locator(
                    selected.provider,
                    &selected.executable,
                    &selected.data_root
                )
            {
                initial = Some(locator.clone());
                selected.session = locator;
            }
            if initial.is_none()
                && selected.session.directory.as_os_str().is_empty()
                && let Some(active_session) = self._sessions.get(active_owner)
                && let Some(preserved_dir) = active_session
                    .conversation
                    .context()
                    .directory
                    .as_ref()
                    .filter(|dir| dir.is_absolute())
                    .cloned()
                    .or_else(|| {
                        active_session
                            .selected
                            .as_ref()
                            .map(|saved| saved.session.directory.clone())
                            .filter(|dir| dir.is_absolute())
                    })
            {
                selected.session.directory = preserved_dir;
            }
            let restore_saved =
                initial.is_none() && !self._ignore_saved_selection && !self._state.loaded();

            let session = self._sessions.get_mut(active_owner).unwrap();
            let waiting_exit = session.is_waiting_exit();
            let close_running = session.is_running();
            session.executable = Some(executable);
            session.connection_settings = Some(settings);
            session.selected = Some(selected);
            session.conversation.connection_changed = false;
            session.conversation.reconnecting();
            session.worker_state = if waiting_exit {
                if close_running {
                    self._effects.push(ChatEffect::CloseSession {
                        owner: active_owner
                    });
                }
                SessionWorkerState::Restarting { initial }
            } else {
                SessionWorkerState::PendingStart {
                    initial,
                    restore_saved
                }
            };
            self._close_history_requested = true;
            if !self._state.loaded()
                && !self._state.pending()
                && let Err(error) = self._state.read()
            {
                self._state_failed(error);
            }
            return Ok(());
        }

        // Cross-provider activation or cold start creates an isolated ManagedSession.
        let previous = self
            ._sessions
            .active()
            .map(|session| (session.conversation.revision(), session.conversation.open));
        self._sessions.park_active(&mut self._effects);
        let owner = self._sessions.allocate_owner();
        let mut conversation = ChatConversation::new(provider, owner, capabilities);
        self._seed_recent_cache(provider, &mut conversation);
        if let Some((prev_revision, prev_open)) = previous {
            conversation.set_revision(prev_revision + 1);
            conversation.open = prev_open;
        }
        conversation.connection_changed = false;
        conversation.reconnecting();

        let mut initial = None;
        let restore_saved = !self._ignore_saved_selection && !self._state.loaded();
        if !self._ignore_saved_selection
            && self._state.loaded()
            && let Some(saved) = &self._state.saved
            && saved.matches(selected.provider, &selected.executable, &selected.data_root)
        {
            initial = Some(saved.session.clone());
            selected.session = saved.session.clone();
        }
        self._sessions.insert_active(
            owner,
            ManagedSession {
                provider,
                conversation,
                selected: Some(selected),
                executable: Some(executable),
                connection_settings: Some(settings),
                worker_state: SessionWorkerState::PendingStart {
                    initial,
                    restore_saved
                }
            }
        );
        self._close_history_requested = true;
        if !self._state.loaded()
            && !self._state.pending()
            && let Err(error) = self._state.read()
        {
            self._state_failed(error);
        }
        Ok(())
    }

    pub(super) fn _start_directory(&mut self, directory: PathBuf) {
        let Some(owner) = self._sessions.active_owner() else {
            return;
        };
        let fallback_executable = self._sessions.get(owner).and_then(|session| {
            session.executable.clone().or_else(|| {
                self._catalog
                    .admitted_executable(self._configuration.as_ref(), session.provider)
            })
        });
        let latest_settings = self._sessions.get(owner).and_then(|session| {
            self._configuration
                .as_ref()
                .and_then(|config| config.resolved_provider_settings(session.provider))
        });
        let Some(session) = self._sessions.get_mut(owner) else {
            return;
        };
        // This transition is only for initial setup after the saved selection was read.
        // Confirmed native sessions keep their own directory during ordinary settings edits.
        if !session.conversation.needs_directory() {
            return;
        }
        if let Some(selected) = &mut session.selected {
            selected.session.directory = directory.clone();
        }
        if let Some(executable) = fallback_executable {
            session.apply_resolved_executable(executable, latest_settings);
        } else {
            if let Some(settings) = latest_settings {
                session.connection_settings = Some(settings);
                session.conversation.connection_changed = false;
            }
            self._catalog.request_background_scan();
        }
        session.conversation.context_mut().directory = Some(directory);
        session.conversation.reconnecting();
        session.worker_state = SessionWorkerState::PendingStart {
            initial: None,
            restore_saved: false
        };
        self._notice |= session.conversation.open;
    }

    pub(super) fn _effective_session_proxy(&self, owner: u64) -> Option<String> {
        let session = self._sessions.get(owner)?;
        if let Some(settings) = &session.connection_settings {
            return settings.proxy.clone();
        }
        self._configuration
            .as_ref()
            .and_then(|config| config.effective_proxy(session.provider).map(str::to_owned))
    }

    pub(super) fn _resolve_working_directory(
        workspace_root: &std::path::Path,
        preferred: Option<PathBuf>
    ) -> std::io::Result<PathBuf> {
        match preferred.filter(|dir| dir.is_absolute()) {
            Some(dir) => Ok(dir),
            None => crate::workspace_directory::allocate(workspace_root)
        }
    }

    fn _maybe_diagnose_proxy(&mut self, owner: u64, error: Option<String>) {
        let Some(error) = error else {
            return;
        };
        let Some(session) = self._sessions.get(owner) else {
            return;
        };
        if !session.provider.adapter().looks_like_network_error(&error) {
            return;
        }
        let Some(proxy) = self._effective_session_proxy(owner) else {
            return;
        };
        self._effects.push(ChatEffect::DiagnoseProxy {
            owner,
            proxy,
            error
        });
    }
}
