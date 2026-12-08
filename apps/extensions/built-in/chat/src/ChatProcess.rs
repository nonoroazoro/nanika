use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nanika_extension_chat::session::{SessionCommand, SessionEvent, SessionLocator};
use nanika_extension_chat::{
    ChatConfig, Provider, ProviderCapabilities, ProviderDetection, ProviderInstallation,
    SavedProviderSession, SessionState, SessionStateChange
};
use nanika_platform::ResolvedExecutable;
use nanika_protocol::{
    ExtensionConfiguration, ExtensionStateResponse, Message, NavigationEffect, ProtocolError,
    SourceRead, TextInvalidation, VIEW_OPEN_ACTION_ID, ViewEvent
};

use crate::chat_conversation::ChatConversation;
use crate::chat_effect::ChatEffect;
use crate::conversation_action::ConversationAction;
use crate::managed_session::{ManagedSession, SessionWorkerState};
use crate::provider_view::ProviderView;

/// Pure state machine for the Chat extension. Emits explicit [`ChatEffect`]s instead of host/worker I/O.
#[derive(Default)]
pub(crate) struct ChatProcess {
    _sessions: BTreeMap<u64, ManagedSession>,
    _active: Option<u64>,
    _next_owner: u64,
    _configuration: Option<ChatConfig>,
    _state: SessionState,
    _ignore_saved_selection: bool,
    _state_deadline: Option<Instant>,
    _providers: ProviderView,
    _providers_dirty: bool,
    _providers_from_conversation: bool,
    _providers_root_open: bool,
    _pending_invoke: Option<(String, u64)>,
    _entry_connecting: bool,
    _entry_failure: bool,
    _remember_provider: Option<Provider>,
    _scan_requested: bool,
    _scan_filtered: bool,
    _ticket: Option<u64>,
    _close_history_requested: bool,
    _reported_work: bool,
    _notice: bool,
    _effects: Vec<ChatEffect>
}

impl ChatProcess {
    pub(crate) fn initialize(&mut self, configuration: ChatConfig) {
        self._configuration = Some(configuration);
        self._flush(None);
    }

    pub(crate) fn take_effects(&mut self) -> Vec<ChatEffect> {
        std::mem::take(&mut self._effects)
    }

    pub(crate) fn has_effects(&self) -> bool {
        !self._effects.is_empty()
    }

    pub(crate) fn is_session_running(&self, owner: u64) -> bool {
        self._sessions
            .get(&owner)
            .is_some_and(ManagedSession::is_running)
    }

    pub(crate) fn discovery_pending(&self) -> bool {
        self._providers.scanning || self._scan_requested || self._ticket.is_some()
    }

    pub(crate) fn history_target_for(
        &self,
        owner: u64
    ) -> Option<(Provider, Option<ResolvedExecutable>, bool)> {
        let session = self._sessions.get(&owner)?;
        let executable = session
            .executable
            .clone()
            .or_else(|| self._admitted_executable(session.provider));
        Some((session.provider, executable, self.discovery_pending()))
    }

    pub(crate) fn state_wait(&self) -> Option<Duration> {
        self._state_deadline
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub(crate) fn on_state_timeout(&mut self) {
        self._state_deadline = None;
        if self._state.expire() {
            self._state_failed(
                "Session selection acknowledgement timed out. Retry to reconcile the saved session."
            );
        }
        self._flush(None);
    }

    pub(crate) fn on_discovery_started(&mut self, ticket: u64) {
        self._ticket = Some(ticket);
    }

    pub(crate) fn on_discovered(
        &mut self,
        ticket: u64,
        result: io::Result<Vec<ProviderInstallation>>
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
        self._notice |= self._providers.open;
        if std::mem::take(&mut self._entry_connecting)
            && let Some(provider) = self._active_session().map(|session| session.provider)
        {
            if let Err(error) = self._connect_provider(provider) {
                if self
                    ._active_session()
                    .is_some_and(ManagedSession::is_running)
                {
                    if let Some(session) = self._active_session_mut() {
                        session.conversation.reconnect_failed(error.message);
                    }
                } else {
                    self._disconnect_active(
                        "The selected CLI is unavailable. Switch provider or check Chat settings."
                    );
                }
            }
            self._notice |= self
                ._active_session()
                .is_some_and(|session| session.conversation.open);
        }
        self._flush(None);
    }

    pub(crate) fn on_session_event(&mut self, owner: u64, event: SessionEvent) {
        let Some(is_active) = self
            ._sessions
            .get(&owner)
            .map(|_| self._active == Some(owner))
        else {
            return;
        };
        if !is_active {
            if let Some(session) = self._sessions.get_mut(&owner) {
                if let SessionEvent::Resumable { locator } = &event
                    && let Some(selected) = &mut session.selected
                {
                    selected.session = locator.clone();
                }
                session.conversation.receive(event);
                if !session.conversation.has_background_work()
                    && session.is_running()
                    && !session.is_retiring()
                {
                    self._effects.push(ChatEffect::CloseSession { owner });
                    session.worker_state = SessionWorkerState::Retiring;
                }
            }
            self._flush(None);
            return;
        }

        // Drain the old worker's FIFO until its terminal event before admitting its replacement.
        if self
            ._sessions
            .get(&owner)
            .is_some_and(ManagedSession::is_restarting)
        {
            return;
        }

        if let SessionEvent::Draft { .. } = &event {
            if let Some(session) = self._sessions.get_mut(&owner)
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
            SessionEvent::Created(created, directory, _) => {
                // Publish immediately so first-turn deltas cannot race the state write.
                // Some providers have not acknowledged any turn yet; this ID is not resumable.
                if let Some(session) = self._sessions.get_mut(&owner)
                    && let Some(selected) = &mut session.selected
                {
                    selected.session.session_id = created.session_id.to_string();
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
                if let Some(session) = self._sessions.get_mut(&owner)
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
            let saved = self._sessions.get_mut(&owner).and_then(|session| {
                let selected = session.selected.as_mut()?;
                selected.session.session_id = id;
                selected.session.directory = directory;
                Some(selected.clone())
            });
            if let Some(saved) = saved
                && let Err(error) = self._state.save(saved)
            {
                self._state_failed(error);
            }
        }

        if let Some(session) = self._sessions.get_mut(&owner) {
            let before = session.conversation.revision();
            session.conversation.receive(event);
            self._notice |= (session.conversation.open
                || session.conversation.child_view() == Some("history"))
                && session.conversation.revision() != before;
        }
        self._prune_if_unreachable(owner);
        self._flush(None);
    }

    pub(crate) fn on_session_closed(&mut self, owner: u64, error: Option<&str>) {
        let is_active = self._active == Some(owner);
        let Some(session) = self._sessions.get_mut(&owner) else {
            return;
        };
        let previous = std::mem::replace(&mut session.worker_state, SessionWorkerState::Idle);
        match previous {
            SessionWorkerState::Restarting {
                executable,
                initial
            } => {
                if let Some(error) = error {
                    session.conversation.disconnected(error);
                    if is_active {
                        self._notice |= session.conversation.open;
                    }
                } else {
                    session.executable = Some(executable.clone());
                    session.worker_state = SessionWorkerState::PendingStart {
                        executable: Some(executable),
                        initial,
                        restore_saved: false
                    };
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
                    session.conversation.disconnected(message);
                    if is_active {
                        self._notice |= session.conversation.open;
                    }
                }
            }
        }
        self._prune_if_unreachable(owner);
        self._flush(None);
    }

    pub(crate) fn requeue_command(&mut self, owner: u64, command: SessionCommand) {
        if let Some(session) = self._sessions.get_mut(&owner) {
            session.conversation.commands.push_front(command);
        }
    }

    pub(crate) fn command_failed(&mut self, owner: u64, command: SessionCommand, error: &str) {
        let is_active = self._active == Some(owner);
        let Some(session) = self._sessions.get_mut(&owner) else {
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
        self._prune_if_unreachable(owner);
        self._flush(None);
    }

    pub(crate) fn state_response(&mut self, id: &str, response: ExtensionStateResponse) {
        let result = self._state.receive(id, response);
        // A matching response either completes the request or queues its bounded reconciliation.
        if result.is_some() {
            self._state_deadline = None;
        }
        match result {
            Some(Ok(SessionStateChange::Loaded)) => {
                let active_owner = self._active;
                let saved_snapshot = self._state.saved.clone();
                let ignore_saved = self._ignore_saved_selection;
                for (&owner, session) in &mut self._sessions {
                    let is_active = Some(owner) == active_owner;
                    let restore_saved = matches!(
                        session.worker_state,
                        SessionWorkerState::PendingStart {
                            restore_saved: true,
                            ..
                        }
                    );
                    if !restore_saved {
                        continue;
                    }
                    let should_apply_saved = !is_active || !ignore_saved;
                    if should_apply_saved
                        && let (Some(saved), Some(selected)) =
                            (&saved_snapshot, &mut session.selected)
                        && saved.matches(
                            selected.provider,
                            &selected.executable,
                            &selected.data_root
                        )
                    {
                        if let SessionWorkerState::PendingStart {
                            initial,
                            restore_saved,
                            ..
                        } = &mut session.worker_state
                        {
                            *initial = Some(saved.session.clone());
                            *restore_saved = false;
                        }
                        session.conversation.context_mut().directory =
                            Some(saved.session.directory.clone());
                        *selected = saved.clone();
                    } else if let SessionWorkerState::PendingStart { restore_saved, .. } =
                        &mut session.worker_state
                    {
                        *restore_saved = false;
                    }
                    if is_active
                        && session.selected.as_ref().is_some_and(|selected| {
                            selected.session.directory.as_os_str().is_empty()
                        })
                    {
                        session.worker_state = SessionWorkerState::Idle;
                        session.conversation.context_mut().directory = None;
                        session.conversation.choose_directory();
                        self._notice |= session.conversation.open;
                    } else if let Some(selected) = &session.selected
                        && !selected.session.directory.as_os_str().is_empty()
                    {
                        session.conversation.context_mut().directory =
                            Some(selected.session.directory.clone());
                    }
                }
                if let Some(provider) = self._remember_provider.take()
                    && let Err(error) = self._state.select_provider(provider)
                {
                    self._state_failed(error);
                }
            }
            Some(Ok(SessionStateChange::Saved)) => {
                if !self._state.pending() {
                    self._ignore_saved_selection = false;
                }
            }
            Some(Err(error)) => self._state_failed(&error),
            None => {}
        }
        self._flush(None);
    }

    pub(crate) fn configuration_changed(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration
    ) {
        let reply = match ChatConfig::from_configuration(&configuration) {
            Ok(configuration) => {
                let directory_for_setup = configuration.directory.clone().filter(|_| {
                    self._active_session()
                        .is_some_and(|session| session.conversation.needs_directory())
                });
                let active_owner = self._active;
                let mut needs_background_scan = false;
                for (&owner, session) in &mut self._sessions {
                    let configured = configuration
                        .providers
                        .iter()
                        .find(|item| item.provider == session.provider && item.enabled);
                    let changed = session.connection_settings.as_ref() != configured;
                    if changed {
                        session.executable = None;
                        if let SessionWorkerState::PendingStart { executable, .. } =
                            &mut session.worker_state
                        {
                            *executable = None;
                        }
                    }
                    if Some(owner) == active_owner {
                        session.conversation.connection_changed = changed;
                        session.conversation.advance_revision();
                        self._notice |= session.conversation.open;
                    } else {
                        needs_background_scan |= session.needs_executable_discovery();
                    }
                }
                self._configuration = Some(configuration);
                self._close_history_requested = true;
                self._ticket = None;
                self._providers.installations.clear();
                self._providers_dirty = true;
                self._scan_requested = self._providers.open || needs_background_scan;
                self._providers.scanning = self._scan_requested;
                self._notice |= self._providers.open;
                self._replace_collection();
                self._advance();
                if let Some(directory) = directory_for_setup {
                    self._start_directory(directory);
                }
                Message::ConfigurationApplied { request_id }
            }
            Err(_) => _error(
                Some(request_id),
                "invalid_configuration",
                "error-invalid-configuration"
            )
        };
        self._flush(Some(reply));
    }

    pub(crate) fn query(&mut self, request_id: String, generation: u64) {
        self._flush(Some(Message::Snapshot {
            request_id,
            generation,
            complete: true,
            replace: true,
            removed: Vec::new(),
            entries: Vec::new()
        }));
    }

    pub(crate) fn invoke(
        &mut self,
        request_id: String,
        generation: u64,
        entry_id: String,
        action_id: String
    ) {
        if entry_id != "chat" || action_id != VIEW_OPEN_ACTION_ID {
            self._flush(Some(_error(
                Some(request_id),
                "unsupported_message",
                "error-unsupported-message"
            )));
            return;
        }
        if self._pending_invoke.is_some() {
            self._flush(Some(_error(
                Some(request_id),
                "invocation_pending",
                "error-invalid-view-event"
            )));
            return;
        }
        self._pending_invoke = Some((request_id, generation));
        self._entry_failure = false;
        if !self._state.loaded()
            && !self._state.pending()
            && let Err(error) = self._state.read()
        {
            self._state_failed(error);
        }
        self._flush(None);
    }

    pub(crate) fn view_event(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        event: ViewEvent
    ) {
        let reply = if matches!(view_id.as_str(), "conversation" | "history" | "modes") {
            self._conversation_event(request_id, generation, revision, &view_id, event)
        } else if self._provider_route_open(&view_id)
            && revision > 0
            && revision <= self._providers.revision
            && let ViewEvent::ActionInvoked {
                action_id,
                item_id: Some(item),
                ..
            } = &event
            && action_id == "chat"
            && let Some(provider) = Provider::ALL
                .into_iter()
                .find(|provider| provider.id() == item)
        {
            self._open_provider(provider, request_id, generation, revision)
        } else if !self._provider_route_open(&view_id)
            || revision == 0
            || revision > self._providers.revision
            || !self._provider_event(event)
        {
            _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            )
        } else {
            self._advance();
            Message::ViewUpdated {
                request_id,
                generation,
                view_id,
                revision: self._providers.revision,
                effect: NavigationEffect::None,
                view: Some(self._providers.publication())
            }
        };
        self._flush(Some(reply));
    }

    pub(crate) fn view_close(&mut self, request_id: String, view_id: String) {
        let reply = if matches!(view_id.as_str(), "history" | "modes") {
            if let Some(session) = self._active_session_mut() {
                session.conversation.close_child(&view_id);
            }
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else if view_id == "conversation" {
            if let Some(session) = self._active_session_mut() {
                session.conversation.open = false;
            }
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else if matches!(view_id.as_str(), "providers" | "provider-switch") {
            // Root inventory and nested switcher share presentation, never route identity.
            if view_id == "providers" {
                self._providers_root_open = false;
            } else {
                self._providers_from_conversation = false;
            }
            self._providers.open = self._providers_root_open || self._providers_from_conversation;
            self._notice &= self._providers.open;
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else {
            _error(
                Some(request_id),
                "unsupported_message",
                "error-unsupported-message"
            )
        };
        self._flush(Some(reply));
    }

    pub(crate) fn text_read(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        read: SourceRead
    ) {
        let reply = if self._provider_route_open(&view_id) {
            match match &read {
                SourceRead::Text(read) => self._providers.read(read),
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
        } else if view_id == "conversation" {
            match self
                ._active_session()
                .filter(|session| session.conversation.open)
                .and_then(|session| session.conversation.read_source(&read))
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
        } else {
            _error(
                Some(request_id),
                "unsupported_message",
                "error-unsupported-message"
            )
        };
        self._flush(Some(reply));
    }

    pub(crate) fn refresh(&mut self, request_id: String, generation: u64) {
        if self._providers.open {
            self._begin_scan();
            self._notice = true;
        }
        self._flush(Some(Message::Refreshed {
            request_id,
            generation
        }));
    }

    fn _allocate_owner(&mut self) -> u64 {
        let owner = self
            ._next_owner
            .checked_add(1)
            .expect("worker identity exhausted");
        self._next_owner = owner;
        owner
    }

    fn _active_session(&self) -> Option<&ManagedSession> {
        self._active.and_then(|owner| self._sessions.get(&owner))
    }

    fn _active_session_mut(&mut self) -> Option<&mut ManagedSession> {
        self._active
            .and_then(|owner| self._sessions.get_mut(&owner))
    }

    fn _is_configured_and_admitted(&self, provider: Provider) -> bool {
        provider.adapter().is_ok()
            && self._configuration.as_ref().is_some_and(|config| {
                config
                    .providers
                    .iter()
                    .any(|item| item.provider == provider && item.enabled)
            })
    }

    fn _admitted_executable(&self, provider: Provider) -> Option<ResolvedExecutable> {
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
                    && matches!(item.detection, ProviderDetection::Detected { .. })
            })
            .and_then(|item| item.executable.clone())
    }

    fn _disconnect_active(&mut self, message: &str) {
        if let Some(session) = self._active_session_mut() {
            session.worker_state = SessionWorkerState::Idle;
            session.conversation.disconnected(message);
            self._notice |= session.conversation.open;
        }
    }

    fn _park_active(&mut self) {
        let Some(owner) = self._active.take() else {
            return;
        };
        let Some(session) = self._sessions.get_mut(&owner) else {
            return;
        };
        session.conversation.open = false;
        let has_work = session.conversation.has_background_work();
        let has_native = session.conversation.native_session().is_some();
        let should_keep = match &mut session.worker_state {
            SessionWorkerState::Running => {
                if !has_work {
                    self._effects.push(ChatEffect::CloseSession { owner });
                    session.worker_state = SessionWorkerState::Retiring;
                }
                true
            }
            SessionWorkerState::Restarting { .. } | SessionWorkerState::Retiring => true,
            SessionWorkerState::PendingStart { .. } => has_work,
            SessionWorkerState::Idle => has_work || has_native
        };
        if !should_keep {
            self._sessions.remove(&owner);
            return;
        }
        while self._sessions.len() > 32 {
            let Some(evict) = self._sessions.iter().find_map(|(&id, entry)| {
                (id != owner
                    && matches!(entry.worker_state, SessionWorkerState::Idle)
                    && !entry.conversation.has_background_work())
                .then_some(id)
            }) else {
                break;
            };
            self._sessions.remove(&evict);
        }
    }

    fn _prune_if_unreachable(&mut self, owner: u64) {
        if self._active != Some(owner)
            && self._sessions.get(&owner).is_some_and(|session| {
                matches!(session.worker_state, SessionWorkerState::Idle)
                    && !session.conversation.has_background_work()
                    && session.conversation.native_session().is_none()
            })
        {
            self._sessions.remove(&owner);
        }
    }

    fn _flush(&mut self, mut reply: Option<Message>) {
        // Navigation and replacement run before refreshing/sending the acknowledgement.
        self._dispatch_active_commands();

        if let Some(message) = reply.as_mut() {
            self._refresh_conversation_reply(message);
        }

        // Work authority precedes the acknowledgement even if the view is hidden.
        self._push_work_notice();

        if let Some(message) = reply {
            if matches!(message, Message::ConfigurationApplied { .. }) {
                self._effects.push(ChatEffect::CancelDiscovery);
            }
            self._effects.push(ChatEffect::SendMessage(message));
        }

        if let Some(invocation) = self._take_invocation_result() {
            self._push_work_notice();
            self._effects.push(ChatEffect::SendMessage(invocation));
        }

        if let Some(configuration) = self._take_discovery_request() {
            self._effects
                .push(ChatEffect::StartDiscovery(configuration));
        }

        if std::mem::take(&mut self._close_history_requested) {
            self._effects.push(ChatEffect::CloseHistory);
        }

        self._emit_session_starts();
        self._emit_running_commands();
        self._push_work_notice();

        if let Some(request) = self._state.take_request() {
            self._state_deadline = Some(Instant::now() + Duration::from_secs(15));
            self._effects.push(ChatEffect::SendMessage(request));
        }

        if let Some(notice) = self._take_views_notice() {
            self._effects.push(ChatEffect::SendMessage(notice));
        }
    }

    fn _push_work_notice(&mut self) {
        let active = self._has_background_work();
        if active != self._reported_work {
            self._reported_work = active;
            self._effects
                .push(ChatEffect::SendMessage(Message::BackgroundWorkChanged {
                    active
                }));
        }
    }

    fn _has_background_work(&self) -> bool {
        self._sessions
            .values()
            .any(|session| session.conversation.has_background_work())
    }

    fn _dispatch_active_commands(&mut self) {
        loop {
            let Some(owner) = self._active else {
                return;
            };
            let Some(mut command) = self._pop_next_active_command(owner) else {
                return;
            };
            if let SessionCommand::New { directory } = &mut command
                && let Some(configured) = self
                    ._configuration
                    .as_ref()
                    .and_then(|config| config.directory.clone())
            {
                *directory = configured;
            }
            match command {
                SessionCommand::New { directory } => {
                    self._handle_new_command(owner, directory);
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
                        Requeue
                    }
                    let route = {
                        let Some(session) = self._sessions.get_mut(&owner) else {
                            continue;
                        };
                        if self._entry_connecting || !session.is_running() {
                            let mut trigger_scan = false;
                            if matches!(session.worker_state, SessionWorkerState::Idle) {
                                if session.executable.is_none() {
                                    // Explicit input retries discovery after a launch/discovery failure.
                                    trigger_scan = true;
                                } else if let (Some(executable), true) = (
                                    session.executable.clone(),
                                    session.conversation.context().directory.is_some()
                                ) {
                                    let initial = session
                                        .selected
                                        .as_ref()
                                        .filter(|saved| !saved.session.session_id.is_empty())
                                        .map(|saved| saved.session.clone());
                                    session.worker_state = SessionWorkerState::PendingStart {
                                        executable: Some(executable),
                                        initial,
                                        restore_saved: false
                                    };
                                }
                            }
                            session.conversation.commands.push_front(command);
                            if trigger_scan {
                                Route::ScanAndRequeue
                            } else {
                                Route::Requeue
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
                            self._begin_scan();
                            return;
                        }
                        Route::Requeue => return
                    }
                }
            }
        }
    }

    fn _pop_next_active_command(&mut self, owner: u64) -> Option<SessionCommand> {
        let session = self._sessions.get_mut(&owner)?;
        let navigation = session.conversation.commands.iter().position(|command| {
            matches!(
                command,
                SessionCommand::New { .. }
                    | SessionCommand::Load { .. }
                    | SessionCommand::History { .. }
            )
        });
        match navigation {
            Some(index) => session.conversation.commands.remove(index),
            None => session.conversation.commands.pop_front()
        }
    }

    fn _handle_new_command(&mut self, previous_owner: u64, directory: PathBuf) {
        let new_owner = self._allocate_owner();
        let (
            provider,
            replacement,
            executable,
            connection_settings,
            mut selected,
            connection_changed
        ) = {
            let Some(current) = self._sessions.get(&previous_owner) else {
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
        let mut draft = {
            let Some(current) = self._sessions.get(&previous_owner) else {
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
        if let Some(current) = self._sessions.get_mut(&previous_owner) {
            current.conversation.transfer_history(&mut draft);
        }
        if let Some(saved) = &mut selected {
            saved.session.session_id.clear();
            saved.session.directory = directory;
        }
        self._park_active();
        self._active = Some(new_owner);
        self._ignore_saved_selection = true;
        self._sessions.insert(
            new_owner,
            ManagedSession {
                provider,
                conversation: draft,
                selected,
                executable,
                connection_settings,
                worker_state: SessionWorkerState::Idle
            }
        );
        self._effects.push(ChatEffect::TransferHistoryOwner {
            previous: previous_owner,
            current: new_owner
        });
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
        let Some((
            active_provider,
            active_revision,
            active_executable,
            connection_changed,
            loading_title
        )) = self._sessions.get(&previous_owner).map(|session| {
            (
                session.provider,
                session.conversation.revision(),
                session.executable.clone(),
                session.conversation.connection_changed,
                session.conversation.loading_title().to_owned()
            )
        })
        else {
            return;
        };

        if self
            ._sessions
            .get(&previous_owner)
            .and_then(|session| session.conversation.native_session())
            == Some(session_id.as_str())
        {
            if let Some(session) = self._sessions.get_mut(&previous_owner) {
                session.conversation.close_history();
                self._notice = true;
            }
            return;
        }

        // Only reuse parked sessions belonging to the same provider; never cross provider boundaries.
        let parked_owner = self._sessions.iter().find_map(|(&id, session)| {
            (id != previous_owner
                && session.provider == active_provider
                && session.conversation.native_session() == Some(session_id.as_str()))
            .then_some(id)
        });

        if let Some(target_owner) = parked_owner {
            let missing_prerequisite = {
                let Some(target) = self._sessions.get(&target_owner) else {
                    return;
                };
                match &target.worker_state {
                    SessionWorkerState::PendingStart { executable, .. } => {
                        executable
                            .as_ref()
                            .or(target.executable.as_ref())
                            .or(active_executable.as_ref())
                            .is_none()
                            || target.conversation.context().directory.is_none()
                    }
                    SessionWorkerState::Retiring => {
                        target
                            .executable
                            .as_ref()
                            .or(active_executable.as_ref())
                            .is_none()
                            || target.conversation.context().directory.is_none()
                    }
                    _ => false
                }
            };
            if missing_prerequisite {
                if let Some(active) = self._sessions.get_mut(&previous_owner) {
                    active.conversation.command_failed(
                        SessionCommand::Load {
                            session: session_id,
                            directory
                        },
                        "The selected CLI or working directory is unavailable. Switch agent or check Chat settings."
                    );
                    self._notice = true;
                }
                return;
            }

            let target_revision = self
                ._sessions
                .get(&target_owner)
                .map(|target| target.conversation.revision())
                .unwrap_or(0);
            let next_revision = active_revision.max(target_revision) + 1;
            let mut target = self._sessions.remove(&target_owner).unwrap();
            // The host route survives session switches, so its revision must never
            // move backwards when an older parked conversation becomes visible.
            target.conversation.set_revision(next_revision);
            if let Some(current) = self._sessions.get_mut(&previous_owner) {
                current
                    .conversation
                    .transfer_history(&mut target.conversation);
            }
            self._park_active();
            self._active = Some(target_owner);
            self._ignore_saved_selection = true;

            if matches!(target.worker_state, SessionWorkerState::Retiring) {
                let executable = target
                    .executable
                    .clone()
                    .or(active_executable)
                    .expect("checked missing_prerequisite above");
                let initial = target
                    .selected
                    .as_ref()
                    .filter(|selected| !selected.session.session_id.is_empty())
                    .map(|selected| selected.session.clone());
                target.worker_state = SessionWorkerState::Restarting {
                    executable,
                    initial
                };
            }
            target.conversation.close_history();
            target.conversation.reopen();
            let saved_to_persist = target
                .selected
                .clone()
                .filter(|saved| !saved.session.session_id.is_empty());
            self._sessions.insert(target_owner, target);
            self._effects.push(ChatEffect::TransferHistoryOwner {
                previous: previous_owner,
                current: target_owner
            });
            self._notice = true;
            if let Some(saved) = saved_to_persist
                && let Err(error) = self._state.save(saved)
            {
                self._state_failed(error);
            }
            return;
        }

        let executable = active_executable.or_else(|| self._admitted_executable(active_provider));
        let Some(executable) = executable else {
            if let Some(active) = self._sessions.get_mut(&previous_owner) {
                active.conversation.command_failed(
                    SessionCommand::Load {
                        session: session_id,
                        directory
                    },
                    "The selected CLI is unavailable. Switch agent or check Chat settings."
                );
                self._notice = true;
            }
            return;
        };
        if directory.as_os_str().is_empty() || !directory.is_absolute() {
            if let Some(active) = self._sessions.get_mut(&previous_owner) {
                active.conversation.command_failed(
                    SessionCommand::Load {
                        session: session_id,
                        directory
                    },
                    "The conversation's working folder is unavailable."
                );
                self._notice = true;
            }
            return;
        }

        let new_owner = self._allocate_owner();
        let locator = SessionLocator {
            session_id,
            directory: directory.clone()
        };
        let mut view = {
            let Some(current) = self._sessions.get(&previous_owner) else {
                return;
            };
            current.conversation.fresh_draft(directory, new_owner)
        };
        view.connection_changed = connection_changed;
        view.set_loading_title(loading_title);
        view.reconnecting();
        if let Some(current) = self._sessions.get_mut(&previous_owner) {
            current.conversation.transfer_history(&mut view);
        }
        let connection_settings = self
            ._sessions
            .get(&previous_owner)
            .and_then(|session| session.connection_settings.clone());
        let mut selected = self
            ._sessions
            .get(&previous_owner)
            .and_then(|session| session.selected.clone());
        if let Some(saved) = &mut selected {
            saved.session = locator.clone();
        }
        self._park_active();
        self._active = Some(new_owner);
        self._ignore_saved_selection = true;
        self._sessions.insert(
            new_owner,
            ManagedSession {
                provider: active_provider,
                conversation: view,
                selected,
                executable: Some(executable.clone()),
                connection_settings,
                worker_state: SessionWorkerState::PendingStart {
                    executable: Some(executable),
                    initial: Some(locator),
                    restore_saved: false
                }
            }
        );
        self._effects.push(ChatEffect::TransferHistoryOwner {
            previous: previous_owner,
            current: new_owner
        });
        self._notice = true;
    }

    fn _emit_session_starts(&mut self) {
        if !self._sessions.values().any(|session| {
            matches!(
                session.worker_state,
                SessionWorkerState::PendingStart {
                    restore_saved: false,
                    ..
                }
            )
        }) {
            return;
        }
        let owners: Vec<u64> = self._sessions.keys().copied().collect();
        for owner in owners {
            let is_active = self._active == Some(owner);
            let (provider, executable, initial, directory) = {
                let Some(session) = self._sessions.get(&owner) else {
                    continue;
                };
                if is_active && session.conversation.connection_changed {
                    continue;
                }
                let SessionWorkerState::PendingStart {
                    executable,
                    initial,
                    restore_saved
                } = &session.worker_state
                else {
                    continue;
                };
                if *restore_saved {
                    continue;
                }
                let executable = executable
                    .clone()
                    .or_else(|| session.executable.clone())
                    .or_else(|| self._admitted_executable(session.provider));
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
                if !is_active
                    && !self._providers.scanning
                    && let Some(session) = self._sessions.get_mut(&owner)
                {
                    session.worker_state = SessionWorkerState::Idle;
                    session.conversation.disconnected(
                        "The agent could not be started. Reopen this conversation and try again."
                    );
                    self._prune_if_unreachable(owner);
                }
                continue;
            };

            let Some(directory) = directory.filter(|dir| !dir.as_os_str().is_empty()) else {
                if let Some(session) = self._sessions.get_mut(&owner) {
                    session.worker_state = SessionWorkerState::Idle;
                    if is_active {
                        session.conversation.choose_directory();
                        self._notice |= session.conversation.open;
                    } else {
                        session
                            .conversation
                            .disconnected("Choose a working directory before starting this agent.");
                        self._prune_if_unreachable(owner);
                    }
                }
                continue;
            };

            if let Some(session) = self._sessions.get_mut(&owner) {
                session.executable = Some(executable.clone());
                session.worker_state = SessionWorkerState::Running;
                if is_active {
                    session.conversation.state_pending();
                }
                let launch_dir = initial
                    .as_ref()
                    .map(|locator| locator.directory.clone())
                    .unwrap_or(directory);
                self._effects.push(ChatEffect::StartSession {
                    owner,
                    provider,
                    executable,
                    directory: launch_dir,
                    initial
                });
            }
        }
    }

    fn _emit_running_commands(&mut self) {
        let active = self._active;
        for (&owner, session) in &mut self._sessions {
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
                let Some(command) = session.conversation.commands.pop_front() else {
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

    fn _take_invocation_result(&mut self) -> Option<Message> {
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
            .filter(|provider| self._is_configured_and_admitted(*provider));
        let (request_id, generation) = self._pending_invoke.take().unwrap();
        self._providers_from_conversation = false;
        if let Some(provider) = preferred {
            let need_switch = self
                ._active_session()
                .is_none_or(|session| session.provider != provider);
            if need_switch {
                let previous_revision = self
                    ._active_session()
                    .map(|session| session.conversation.revision());
                self._park_active();
                let owner = self._allocate_owner();
                let mut conversation =
                    ChatConversation::new(provider, owner, _capabilities(provider));
                if let Some(prev) = previous_revision {
                    conversation.set_revision(prev + 1);
                }
                conversation.discovering();
                self._active = Some(owner);
                self._sessions.insert(
                    owner,
                    ManagedSession {
                        provider,
                        conversation,
                        selected: None,
                        executable: None,
                        connection_settings: None,
                        worker_state: SessionWorkerState::Idle
                    }
                );
                self._entry_connecting = true;
                self._begin_scan();
            } else if self
                ._active_session()
                .is_some_and(|session| session.conversation.connection_changed)
            {
                if let Some(session) = self._active_session_mut() {
                    session.conversation.discovering();
                }
                self._entry_connecting = true;
                self._begin_scan();
            }
            let conversation = &mut self._active_session_mut().unwrap().conversation;
            conversation.reopen();
            return Some(Message::Result {
                request_id,
                generation,
                effect: NavigationEffect::Push {
                    view_id: "conversation".into(),
                    revision: conversation.revision(),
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
            effect: NavigationEffect::Push {
                view_id: "providers".into(),
                revision: self._providers.revision,
                view: Box::new(self._providers.publication())
            }
        })
    }

    fn _take_discovery_request(&mut self) -> Option<ChatConfig> {
        if !std::mem::take(&mut self._scan_requested) {
            return None;
        }
        let mut configuration = self._configuration.clone()?;
        self._scan_filtered = self._entry_connecting && !self._providers.open;
        if self._scan_filtered
            && let Some(active_provider) = self._active_session().map(|session| session.provider)
        {
            // Opening the remembered provider must never probe unrelated CLIs.
            configuration
                .providers
                .retain(|settings| settings.provider == active_provider);
        }
        Some(configuration)
    }

    fn _take_views_notice(&mut self) -> Option<Message> {
        let context = self
            ._active_session()
            .filter(|session| !session.conversation.connection_changed)
            .filter(|session| {
                session.selected.as_ref().is_some_and(|selected| {
                    self._providers.installations.iter().any(|installation| {
                        installation.provider == selected.provider
                            && installation.executable.as_ref().is_some_and(|executable| {
                                executable.candidate.canonical_path == selected.executable
                            })
                    })
                })
            })
            .map(|session| session.conversation.context().metadata(session.provider))
            .unwrap_or_default();
        let provider = self
            ._active_session()
            .and_then(|session| session.selected.as_ref().map(|selected| selected.provider));
        if context != self._providers.session_context
            || provider != self._providers.session_provider
        {
            self._providers.session_provider = provider;
            self._providers.session_context = context;
            self._advance();
            self._notice |= self._providers.open;
        }
        std::mem::take(&mut self._notice).then_some(Message::ViewsChanged {
            text: TextInvalidation { documents: None }
        })
    }

    fn _refresh_conversation_reply(&self, response: &mut Message) {
        if let Message::ViewUpdated {
            effect:
                NavigationEffect::Push {
                    view_id,
                    revision,
                    view
                },
            ..
        } = response
            && view_id == "conversation"
            && let Some(session) = self._active_session()
        {
            *revision = session.conversation.revision();
            **view = session.conversation.publication_for("conversation");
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
                NavigationEffect::Push { .. } | NavigationEffect::Promote { .. }
            )
            && let Some(session) = self._active_session()
        {
            *revision = session.conversation.revision();
            *view = Some(session.conversation.publication_for("conversation"));
        }
    }

    fn _state_failed(&mut self, error: &str) {
        for session in self._sessions.values_mut() {
            if matches!(
                session.worker_state,
                SessionWorkerState::PendingStart {
                    restore_saved: true,
                    ..
                }
            ) {
                session.worker_state = SessionWorkerState::Idle;
                session.conversation.disconnected(error);
            }
        }
        self._entry_failure |= self._pending_invoke.is_some();
        if let Some(session) = self._active_session_mut() {
            session.conversation.state_failed(error);
            self._notice |= session.conversation.open;
        }
    }

    fn _connect_provider(&mut self, provider: Provider) -> Result<(), ProtocolError> {
        let unavailable = || {
            ProtocolError::new(
                "provider_unavailable",
                nanika_protocol::message("error-conversation-provider-unavailable", [])
            )
        };
        let adapter = provider.adapter().map_err(|_| unavailable())?;
        let capabilities = adapter.capabilities();
        let settings = self
            ._configuration
            .as_ref()
            .and_then(|configuration| {
                configuration
                    .providers
                    .iter()
                    .find(|item| item.provider == provider && item.enabled)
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
            ._active_session()
            .is_some_and(|session| session.provider == provider);

        if same_provider {
            let active_owner = self._active.unwrap();
            let detached = self._sessions.get(&active_owner).is_some_and(|session| {
                session.is_running() && session.conversation.has_background_work()
            });
            if detached {
                let new_owner = self._allocate_owner();
                let previous_open = self._sessions[&active_owner].conversation.open;
                let mut draft = self._sessions[&active_owner]
                    .conversation
                    .fresh_draft(directory, new_owner);
                draft.open = previous_open;
                draft.connection_changed = false;
                draft.reconnecting();
                if let Some(current) = self._sessions.get_mut(&active_owner) {
                    current.conversation.transfer_history(&mut draft);
                }
                self._park_active();
                self._active = Some(new_owner);
                self._sessions.insert(
                    new_owner,
                    ManagedSession {
                        provider,
                        conversation: draft,
                        selected: Some(selected),
                        executable: Some(executable.clone()),
                        connection_settings: Some(settings),
                        worker_state: SessionWorkerState::PendingStart {
                            executable: Some(executable),
                            initial: None,
                            restore_saved: false
                        }
                    }
                );
                self._effects.push(ChatEffect::TransferHistoryOwner {
                    previous: active_owner,
                    current: new_owner
                });
                self._close_history_requested = true;
                if let Err(error) = self._state.clear_selection() {
                    self._state_failed(error);
                }
                return Ok(());
            }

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

            let session = self._sessions.get_mut(&active_owner).unwrap();
            let restarting = session.executable.is_some() && session.is_running();
            session.executable = Some(executable.clone());
            session.connection_settings = Some(settings);
            session.selected = Some(selected);
            session.conversation.connection_changed = false;
            session.conversation.reconnecting();
            session.worker_state = if restarting {
                self._effects.push(ChatEffect::CloseSession {
                    owner: active_owner
                });
                SessionWorkerState::Restarting {
                    executable,
                    initial
                }
            } else {
                SessionWorkerState::PendingStart {
                    executable: Some(executable),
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
            ._active_session()
            .map(|session| (session.conversation.revision(), session.conversation.open));
        self._park_active();
        let owner = self._allocate_owner();
        let mut conversation = ChatConversation::new(provider, owner, capabilities);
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
        self._active = Some(owner);
        self._sessions.insert(
            owner,
            ManagedSession {
                provider,
                conversation,
                selected: Some(selected),
                executable: Some(executable.clone()),
                connection_settings: Some(settings),
                worker_state: SessionWorkerState::PendingStart {
                    executable: Some(executable),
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

    fn _open_provider(
        &mut self,
        provider: Provider,
        request_id: String,
        generation: u64,
        revision: u64
    ) -> Message {
        let needs_connect = self._active_session().is_none_or(|session| {
            session.conversation.connection_changed
                || session.provider != provider
                || session.executable.is_none()
        });
        if needs_connect && let Err(error) = self._connect_provider(provider) {
            return Message::Error {
                request_id: Some(request_id),
                error
            };
        }
        if self._state.loaded() || self._state.pending() {
            if let Err(error) = self._state.select_provider(provider) {
                self._state_failed(error);
            }
        } else {
            self._remember_provider = Some(provider);
        }
        let from_conversation = self._providers_from_conversation;
        let conversation = &mut self._active_session_mut().unwrap().conversation;
        conversation.reopen();
        let effect = if from_conversation {
            NavigationEffect::Pop
        } else {
            NavigationEffect::Push {
                view_id: "conversation".into(),
                revision: conversation.revision(),
                view: Box::new(conversation.publication())
            }
        };
        Message::ViewUpdated {
            request_id,
            generation,
            view_id: if from_conversation {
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
        event: ViewEvent
    ) -> Message {
        let Some(owner) = self._active else {
            return _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            );
        };
        let (child_before, result) = {
            let Some(session) = self._sessions.get_mut(&owner).filter(|s| {
                s.conversation.open && revision > 0 && revision <= s.conversation.revision()
            }) else {
                return _error(
                    Some(request_id),
                    "invalid_view_event",
                    "error-invalid-view-event"
                );
            };
            let child_before = session.conversation.child_view();
            let result = session.conversation.view_event(event);
            (child_before, result)
        };

        let Ok(action) = result else {
            return _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            );
        };

        match action {
            ConversationAction::SwitchProvider => {
                self._providers.open = true;
                self._providers_from_conversation = true;
                self._begin_scan();
                return Message::ViewUpdated {
                    request_id,
                    generation,
                    view_id: "conversation".into(),
                    revision,
                    effect: NavigationEffect::Push {
                        view_id: "provider-switch".into(),
                        revision: self._providers.revision,
                        view: Box::new(self._providers.publication())
                    },
                    view: None
                };
            }
            ConversationAction::UseDefaultDirectory => {
                let started = match crate::default_directory::create(&std::env::temp_dir()) {
                    Ok(directory) => {
                        self._start_directory(directory);
                        true
                    }
                    Err(error) => {
                        self._sessions
                            .get_mut(&owner)
                            .unwrap()
                            .conversation
                            .disconnected(&format!(
                                "A temporary working directory could not be created: {error}"
                            ));
                        false
                    }
                };
                let conversation = &self._sessions[&owner].conversation;
                let effect = if started && self._providers_root_open {
                    NavigationEffect::Promote {
                        view_id: "conversation".into()
                    }
                } else {
                    NavigationEffect::None
                };
                return Message::ViewUpdated {
                    request_id,
                    generation,
                    view_id: "conversation".into(),
                    revision: conversation.revision(),
                    effect,
                    view: Some(conversation.publication_for(view_id))
                };
            }
            ConversationAction::RetryConnection => {
                let (has_executable, connection_changed, provider, is_running, selected) = {
                    let session = &self._sessions[&owner];
                    (
                        session.executable.is_some(),
                        session.conversation.connection_changed,
                        session.provider,
                        session.is_running(),
                        session.selected.clone()
                    )
                };
                if !has_executable || (connection_changed && self._providers_dirty) {
                    if let Some(session) = self._sessions.get_mut(&owner) {
                        session.conversation.discovering();
                    }
                    self._entry_connecting = true;
                    self._begin_scan();
                    let conversation = &self._sessions[&owner].conversation;
                    return Message::ViewUpdated {
                        request_id,
                        generation,
                        view_id: "conversation".into(),
                        revision: conversation.revision(),
                        effect: NavigationEffect::None,
                        view: Some(conversation.publication_for(view_id))
                    };
                }
                if connection_changed {
                    if let Err(error) = self._connect_provider(provider) {
                        self._sessions
                            .get_mut(&owner)
                            .unwrap()
                            .conversation
                            .reconnect_failed(error.message);
                    }
                    let conversation = &self._sessions[&owner].conversation;
                    return Message::ViewUpdated {
                        request_id,
                        generation,
                        view_id: "conversation".into(),
                        revision: conversation.revision(),
                        effect: NavigationEffect::None,
                        view: Some(conversation.publication_for(view_id))
                    };
                }
                if let Some(selected) = selected {
                    let locator = (!selected.session.session_id.is_empty())
                        .then_some(selected.session.clone());
                    let directory = if !selected.session.directory.as_os_str().is_empty() {
                        Some(selected.session.directory)
                    } else {
                        self._configuration
                            .as_ref()
                            .and_then(|config| config.directory.clone())
                    };
                    let Some(directory) = directory else {
                        let session = self._sessions.get_mut(&owner).unwrap();
                        session.conversation.choose_directory();
                        self._notice |= session.conversation.open;
                        return Message::ViewUpdated {
                            request_id,
                            generation,
                            view_id: "conversation".into(),
                            revision: session.conversation.revision(),
                            effect: NavigationEffect::None,
                            view: Some(session.conversation.publication_for(view_id))
                        };
                    };
                    let session = self._sessions.get_mut(&owner).unwrap();
                    let executable = session.executable.clone().unwrap();
                    session.conversation.context_mut().directory = Some(directory);
                    session.conversation.reconnecting();
                    session.worker_state = if is_running {
                        self._effects.push(ChatEffect::CloseSession { owner });
                        SessionWorkerState::Restarting {
                            executable,
                            initial: locator
                        }
                    } else {
                        SessionWorkerState::PendingStart {
                            executable: Some(executable),
                            initial: locator,
                            restore_saved: false
                        }
                    };
                }
            }
            ConversationAction::RetryState => {
                if let Err(error) = self._state.retry() {
                    self._sessions
                        .get_mut(&owner)
                        .unwrap()
                        .conversation
                        .state_failed(error);
                }
            }
            ConversationAction::None => {}
        }

        let conversation = &self._sessions[&owner].conversation;
        if view_id == "conversation"
            && child_before.is_none()
            && let Some(child) = conversation.child_view()
        {
            return Message::ViewUpdated {
                request_id,
                generation,
                view_id: view_id.into(),
                revision: conversation.revision(),
                effect: NavigationEffect::Push {
                    view_id: child.into(),
                    revision: conversation.revision(),
                    view: Box::new(conversation.publication_for(child))
                },
                view: Some(conversation.publication_for("conversation"))
            };
        }
        if child_before == Some(view_id) && conversation.child_view().is_none() {
            let effect = if view_id == "history" {
                NavigationEffect::Promote {
                    view_id: "conversation".into()
                }
            } else {
                NavigationEffect::Pop
            };
            return Message::ViewUpdated {
                request_id,
                generation,
                view_id: view_id.into(),
                revision,
                effect,
                view: None
            };
        }
        Message::ViewUpdated {
            request_id,
            generation,
            view_id: view_id.into(),
            revision: conversation.revision(),
            effect: NavigationEffect::None,
            view: Some(conversation.publication_for(view_id))
        }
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

    fn _start_directory(&mut self, directory: PathBuf) {
        let Some(owner) = self._active else {
            return;
        };
        let Some(session) = self._sessions.get_mut(&owner) else {
            return;
        };
        let Some(executable) = session.executable.clone() else {
            return;
        };
        let Some(selected) = &mut session.selected else {
            return;
        };
        // This transition is only for initial setup after the saved selection was read.
        // Confirmed native sessions keep their own directory during ordinary settings edits.
        if !session.conversation.needs_directory() || session.conversation.connection_changed {
            return;
        }
        selected.session.directory = directory.clone();
        session.conversation.context_mut().directory = Some(directory);
        session.conversation.reconnecting();
        session.worker_state = SessionWorkerState::PendingStart {
            executable: Some(executable),
            initial: None,
            restore_saved: false
        };
        self._notice |= session.conversation.open;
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

    fn _provider_event(&mut self, event: ViewEvent) -> bool {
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

fn _capabilities(provider: Provider) -> ProviderCapabilities {
    provider
        .adapter()
        .map(|adapter| adapter.capabilities())
        .unwrap_or_else(|_| ProviderCapabilities::minimal())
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
