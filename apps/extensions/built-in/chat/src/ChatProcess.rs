use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nanika_extension_chat::{
    ChatConfig, Provider, ProviderCapabilities, ProviderHistoryEntry, ProviderInstallation,
    SessionState, SessionStateChange, sanitize_metadata
};
use nanika_platform::ResolvedExecutable;
use nanika_protocol::{
    ExtensionConfiguration, ExtensionStateResponse, Message, NavigationEffect, ProtocolError
};

use crate::chat_effect::ChatEffect;
use crate::managed_session::{ManagedSession, SessionWorkerState};
use crate::provider_catalog::ProviderCatalog;
use crate::session_pool::SessionPool;

pub(super) const CLI_UNAVAILABLE_MESSAGE: &str =
    "The selected CLI is unavailable. Switch agent or check Chat settings.";

/// Pure state machine for the Chat extension. Emits explicit [`ChatEffect`]s instead of host/worker I/O.
pub(crate) struct ChatProcess {
    _workspace_root: PathBuf,
    _sessions: SessionPool,
    _catalog: ProviderCatalog,
    _configuration: Option<ChatConfig>,
    _state: SessionState,
    _ignore_saved_selection: bool,
    _state_deadline: Option<Instant>,
    _pending_invoke: Option<(String, u64)>,
    _entry_connecting: bool,
    _entry_failure: bool,
    _remember_provider: Option<Provider>,
    _recent_cache: HashMap<Provider, Vec<ProviderHistoryEntry>>,
    _close_history_requested: bool,
    _notice: bool,
    _effects: Vec<ChatEffect>
}

impl ChatProcess {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
        Self {
            _workspace_root: workspace_root,
            _sessions: SessionPool::default(),
            _catalog: ProviderCatalog::default(),
            _configuration: None,
            _state: SessionState::default(),
            _ignore_saved_selection: false,
            _state_deadline: None,
            _pending_invoke: None,
            _entry_connecting: false,
            _entry_failure: false,
            _remember_provider: None,
            _recent_cache: HashMap::new(),
            _close_history_requested: false,
            _notice: false,
            _effects: Vec::new()
        }
    }

    #[cfg(test)]
    pub(crate) fn workspace_root(&self) -> &std::path::Path {
        &self._workspace_root
    }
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
        self._sessions.is_running(owner)
    }

    pub(crate) fn discovery_pending(&self) -> bool {
        self._catalog.discovery_pending()
    }

    pub(crate) fn history_target_for(
        &self,
        owner: u64
    ) -> Option<(Provider, Option<ResolvedExecutable>, Option<String>, bool)> {
        let session = self._sessions.get(owner)?;
        let executable = session.executable.clone().or_else(|| {
            self._catalog
                .admitted_executable(self._configuration.as_ref(), session.provider)
        });
        let proxy = self
            ._configuration
            .as_ref()
            .and_then(|config| config.effective_proxy(session.provider).map(str::to_owned))
            .or_else(|| {
                if self._configuration.is_none() {
                    session
                        .connection_settings
                        .as_ref()
                        .and_then(|settings| settings.proxy.clone())
                } else {
                    None
                }
            });
        Some((
            session.provider,
            executable,
            proxy,
            self.discovery_pending()
        ))
    }

    pub(crate) fn on_proxy_tested(
        &mut self,
        request_id: String,
        generation: u64,
        result: Result<u64, String>
    ) {
        let reply = match result {
            Ok(_) => Message::Result {
                request_id,
                generation,
                effect: NavigationEffect::None
            },
            Err(detail) => {
                let mut error = ProtocolError::new(
                    "proxy_unreachable",
                    nanika_protocol::message("error-proxy-unreachable", [])
                );
                let detail = sanitize_metadata(&detail, 256);
                if !detail.is_empty() {
                    error = error.with_detail(detail);
                }
                Message::Error {
                    request_id: Some(request_id),
                    error
                }
            }
        };
        self._flush(Some(reply));
    }

    pub(crate) fn on_proxy_diagnosed(
        &mut self,
        owner: u64,
        proxy: String,
        error: String,
        reachable: bool
    ) {
        if reachable {
            return;
        }
        let is_active = self._sessions.active_owner() == Some(owner);
        if self._effective_session_proxy(owner).as_deref() != Some(proxy.as_str()) {
            return;
        }
        let Some(session) = self._sessions.get_mut(owner) else {
            return;
        };
        let display_proxy = nanika_extension_chat::proxy_probe::display_proxy_endpoint(&proxy);
        let explanation = nanika_protocol::message(
            "error-proxy-connection-failed",
            [("proxy".into(), display_proxy.into())]
        );
        if session
            .conversation
            .update_error_explanation(&error, explanation)
            && is_active
        {
            self._notice |= session.conversation.open;
            self._flush(None);
        }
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
        self._catalog.on_discovery_started(ticket);
    }

    pub(crate) fn on_discovered(
        &mut self,
        ticket: u64,
        result: io::Result<Vec<ProviderInstallation>>
    ) {
        if !self._catalog.on_discovered(ticket, result) {
            return;
        }
        self._notice |= self._catalog.is_open();
        if std::mem::take(&mut self._entry_connecting)
            && let Some(provider) = self._sessions.active().map(|session| session.provider)
        {
            if let Err(error) = self._connect_provider(provider) {
                let stale_idle_owner = self._sessions.active_owner().filter(|&owner| {
                    self._sessions.get(owner).is_some_and(|session| {
                        session.is_running() && !session.conversation.has_worker_in_flight_work()
                    })
                });
                if let Some(owner) = stale_idle_owner
                    && let Some(session) = self._sessions.get_mut(owner)
                {
                    self._effects.push(ChatEffect::CloseSession { owner });
                    session.worker_state = crate::managed_session::SessionWorkerState::Retiring;
                    session.conversation.disconnected(CLI_UNAVAILABLE_MESSAGE);
                } else if self
                    ._sessions
                    .active()
                    .is_some_and(ManagedSession::is_running)
                {
                    if let Some(session) = self._sessions.active_mut() {
                        session.conversation.reconnect_failed(error.message);
                    }
                } else {
                    self._notice |= self._sessions.disconnect_active(CLI_UNAVAILABLE_MESSAGE);
                }
            }
            self._notice |= self
                ._sessions
                .active()
                .is_some_and(|session| session.conversation.open);
        }
        if let Some(session) = self._sessions.active_mut()
            && session.conversation.needs_directory()
            && session.conversation.recent_history_snapshot().is_none()
            && (session.executable.is_some()
                || self
                    ._catalog
                    .admitted_executable(self._configuration.as_ref(), session.provider)
                    .is_some())
        {
            session.conversation.reset_setup_history_prefetch();
        }
        self._apply_active_connection_change();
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
                let active_owner = self._sessions.active_owner();
                let saved_snapshot = self._state.saved.clone();
                let ignore_saved = self._ignore_saved_selection;
                for (&owner, session) in self._sessions.values_mut() {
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
                        if let Some(entries) = self._recent_cache.get(&session.provider) {
                            session.conversation.seed_recent_history(entries.clone());
                        }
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
                let discovery_affected = self._configuration.as_ref().is_none_or(|previous| {
                    previous.providers.len() != configuration.providers.len()
                        || previous.providers.iter().zip(&configuration.providers).any(
                            |(prev, next)| {
                                prev.provider != next.provider
                                    || prev.enabled != next.enabled
                                    || prev.executable != next.executable
                            }
                        )
                });
                let directory_for_setup = configuration.directory.clone().filter(|_| {
                    self._sessions
                        .active()
                        .is_some_and(|session| session.conversation.needs_directory())
                });
                let (needs_background_scan, open_notice) =
                    self._sessions.mark_configuration_changed(&configuration);
                self._notice |= open_notice;
                if discovery_affected {
                    self._recent_cache.clear();
                } else {
                    for provider in Provider::ALL {
                        let changed = self._configuration.as_ref().is_none_or(|previous| {
                            previous.resolved_provider_settings(provider)
                                != configuration.resolved_provider_settings(provider)
                        });
                        if changed {
                            self._recent_cache.remove(&provider);
                        }
                    }
                }
                if let Some(session) = self._sessions.active_mut()
                    && session.conversation.needs_directory()
                {
                    session.conversation.reset_setup_history_prefetch();
                }
                self._configuration = Some(configuration);
                self._close_history_requested = true;
                if discovery_affected {
                    self._effects.push(ChatEffect::CancelDiscovery);
                }
                let active_needs_scan = self._sessions.active().is_some_and(|session| {
                    let enabled = self._configuration.as_ref().is_some_and(|config| {
                        config
                            .resolved_provider_settings(session.provider)
                            .is_some()
                    });
                    session.conversation.connection_changed
                        && enabled
                        && (discovery_affected
                            || self
                                ._catalog
                                .admitted_executable(self._configuration.as_ref(), session.provider)
                                .is_none())
                });
                self._catalog.on_configuration_changed(
                    discovery_affected,
                    needs_background_scan || active_needs_scan
                );
                self._notice |= self._catalog.is_open();
                if let Some(directory) = directory_for_setup {
                    self._start_directory(directory);
                }
                self._apply_active_connection_change();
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

    fn _flush(&mut self, mut reply: Option<Message>) {
        // Navigation and replacement run before refreshing/sending the acknowledgement.
        self._dispatch_active_commands();

        if let Some(message) = reply.as_mut() {
            self._refresh_conversation_reply(message);
        }

        // Work authority precedes the acknowledgement even if the view is hidden.
        self._sessions.push_work_notice(&mut self._effects);

        if let Some(message) = reply {
            self._effects.push(ChatEffect::SendMessage(message));
        }

        if let Some(invocation) = self._take_invocation_result() {
            self._sessions.push_work_notice(&mut self._effects);
            self._effects.push(ChatEffect::SendMessage(invocation));
        }

        let active_provider = self._sessions.active().map(|session| session.provider);
        if let Some(configuration) = self._catalog.take_discovery_request(
            self._configuration.as_ref(),
            self._entry_connecting,
            active_provider
        ) {
            self._effects
                .push(ChatEffect::StartDiscovery(configuration));
        }

        if std::mem::take(&mut self._close_history_requested) {
            self._effects.push(ChatEffect::CloseHistory);
        }

        self._emit_session_starts();
        self._emit_setup_history_prefetch();
        self._emit_running_commands();
        self._sessions.push_work_notice(&mut self._effects);

        if let Some(request) = self._state.take_request() {
            self._state_deadline = Some(Instant::now() + Duration::from_secs(15));
            self._effects.push(ChatEffect::SendMessage(request));
        }

        if let Some(notice) = self._take_views_notice() {
            self._effects.push(ChatEffect::SendMessage(notice));
        }
    }

    fn _emit_setup_history_prefetch(&mut self) {
        let Some(owner) = self._sessions.active_owner() else {
            return;
        };
        let admitted = self._sessions.get(owner).is_some_and(|session| {
            session.executable.is_some()
                || self
                    ._catalog
                    .admitted_executable(self._configuration.as_ref(), session.provider)
                    .is_some()
        });
        if !admitted {
            return;
        }
        let Some(session) = self._sessions.get_mut(owner) else {
            return;
        };
        if !session.conversation.open
            || !session.conversation.needs_directory()
            || session.conversation.child_view().is_some()
        {
            return;
        }
        if let Some((command, shows_loading)) = session.conversation.take_setup_history_prefetch() {
            self._notice |= shows_loading;
            self._effects
                .push(ChatEffect::RequestHistory { owner, command });
        }
    }

    pub(super) fn _seed_recent_cache(
        &self,
        provider: Provider,
        conversation: &mut crate::chat_conversation::ChatConversation
    ) {
        if let Some(entries) = self._recent_cache.get(&provider) {
            conversation.seed_recent_history(entries.clone());
        }
    }

    fn _state_failed(&mut self, error: &str) {
        self._notice |= self._sessions.fail_pending_restores(error);
        self._entry_failure |= self._pending_invoke.is_some();
    }
}

fn _capabilities(provider: Provider) -> ProviderCapabilities {
    provider.adapter().capabilities()
}

fn _error(request_id: Option<String>, code: &str, reference: &str) -> Message {
    Message::Error {
        request_id,
        error: ProtocolError::new(code, nanika_protocol::message(reference, []))
    }
}

#[cfg(test)]
impl Default for ChatProcess {
    fn default() -> Self {
        Self::new(std::env::temp_dir().join(format!(
            "nanika-chat-test-workspaces-{}",
            std::process::id()
        )))
    }
}

#[path = "chat_process_sessions.rs"]
mod sessions;
#[path = "chat_process_views.rs"]
mod views;

#[cfg(test)]
#[path = "../tests/ChatProcess.rs"]
mod tests;
