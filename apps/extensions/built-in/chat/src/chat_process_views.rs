use nanika_extension_chat::Provider;
use nanika_protocol::{
    Message, NavigationEffect, SourceRead, TextInvalidation, VIEW_OPEN_ACTION_ID, ViewEvent
};

use super::{_capabilities, _error, ChatProcess};
use crate::chat_conversation::ChatConversation;
use crate::chat_effect::ChatEffect;
use crate::conversation_action::ConversationAction;
use crate::managed_session::{ManagedSession, SessionWorkerState};

impl ChatProcess {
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
        if entry_id == nanika_protocol::SETTINGS_ENTRY_ID
            && let Some(target) = _proxy_test_target(&action_id)
        {
            if self
                ._configuration
                .as_ref()
                .is_some_and(|config| config.invalid_proxies.contains(&target))
            {
                self._flush(Some(_error(
                    Some(request_id),
                    "invalid_proxy",
                    "error-invalid-proxy"
                )));
                return;
            }
            let proxy = self
                ._configuration
                .as_ref()
                .and_then(|config| match target {
                    None => config.proxy.clone(),
                    Some(provider) => config
                        .provider(provider)
                        .and_then(|settings| settings.proxy.clone())
                });
            if let Some(proxy) = proxy {
                self._effects.push(ChatEffect::TestProxy {
                    request_id,
                    generation,
                    proxy
                });
            } else {
                self._flush(Some(_error(
                    Some(request_id),
                    "proxy_not_configured",
                    "error-proxy-not-configured"
                )));
            }
            return;
        }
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
        } else if self._catalog.route_open(&view_id)
            && revision > 0
            && revision <= self._catalog.revision()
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
        } else if !self._catalog.route_open(&view_id)
            || revision == 0
            || revision > self._catalog.revision()
            || !self._catalog.handle_event(event)
        {
            _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            )
        } else {
            self._catalog.advance();
            Message::ViewUpdated {
                request_id,
                generation,
                view_id,
                revision: self._catalog.revision(),
                effect: NavigationEffect::None,
                view: Some(self._catalog.publication())
            }
        };
        self._flush(Some(reply));
    }

    pub(crate) fn view_close(&mut self, request_id: String, view_id: String) {
        let reply = if matches!(view_id.as_str(), "history" | "modes") {
            if let Some(session) = self._sessions.active_mut() {
                session.conversation.close_child(&view_id);
            }
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else if view_id == "conversation" {
            if let Some(session) = self._sessions.active_mut() {
                session.conversation.open = false;
            }
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else if matches!(view_id.as_str(), "providers" | "provider-switch") {
            // Root inventory and nested switcher share presentation, never route identity.
            self._catalog.close_route(&view_id);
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
        let reply = if self._catalog.route_open(&view_id) {
            match match &read {
                SourceRead::Text(read) => self._catalog.read(read),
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
                ._sessions
                .active()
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
        if self._catalog.is_open() {
            self._catalog.begin_scan();
            self._notice = true;
        }
        self._flush(Some(Message::Refreshed {
            request_id,
            generation
        }));
    }

    pub(super) fn _take_invocation_result(&mut self) -> Option<Message> {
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
        let preferred = self._state.preferred.filter(|provider| {
            self._catalog
                .is_configured_and_admitted(self._configuration.as_ref(), *provider)
        });
        let (request_id, generation) = self._pending_invoke.take().unwrap();
        self._catalog.clear_from_conversation();
        if let Some(provider) = preferred {
            let need_switch = self
                ._sessions
                .active()
                .is_none_or(|session| session.provider != provider);
            if need_switch {
                let previous_revision = self
                    ._sessions
                    .active()
                    .map(|session| session.conversation.revision());
                self._sessions.park_active(&mut self._effects);
                let owner = self._sessions.allocate_owner();
                let mut conversation =
                    ChatConversation::new(provider, owner, _capabilities(provider));
                self._seed_recent_cache(provider, &mut conversation);
                if let Some(prev) = previous_revision {
                    conversation.set_revision(prev + 1);
                }
                conversation.discovering();
                self._sessions.insert_active(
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
                self._catalog.begin_scan();
            } else if self._sessions.active().is_some_and(|session| {
                session.conversation.connection_changed
                    && !session.conversation.has_worker_in_flight_work()
            }) {
                if let Some(session) = self._sessions.active_mut() {
                    session.conversation.discovering();
                }
                self._entry_connecting = true;
                self._catalog.begin_scan();
            }
            let conversation = &mut self._sessions.active_mut().unwrap().conversation;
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
        self._catalog.open_root();
        Some(Message::Result {
            request_id,
            generation,
            effect: NavigationEffect::Push {
                view_id: "providers".into(),
                revision: self._catalog.revision(),
                view: Box::new(self._catalog.publication())
            }
        })
    }

    pub(super) fn _take_views_notice(&mut self) -> Option<Message> {
        let context = self
            ._sessions
            .active()
            .filter(|session| !session.conversation.connection_changed)
            .filter(|session| {
                session.selected.as_ref().is_some_and(|selected| {
                    self._catalog
                        .matches_installed_executable(selected.provider, &selected.executable)
                })
            })
            .map(|session| session.conversation.context().metadata(session.provider))
            .unwrap_or_default();
        let provider = self
            ._sessions
            .active()
            .and_then(|session| session.selected.as_ref().map(|selected| selected.provider));
        if self._catalog.sync_session_context(provider, context) {
            self._notice |= self._catalog.is_open();
        }
        std::mem::take(&mut self._notice).then_some(Message::ViewsChanged {
            text: TextInvalidation { documents: None }
        })
    }

    pub(super) fn _refresh_conversation_reply(&self, response: &mut Message) {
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
            && let Some(session) = self._sessions.active()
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
            && let Some(session) = self._sessions.active()
        {
            *revision = session.conversation.revision();
            *view = Some(session.conversation.publication_for("conversation"));
        }
    }

    fn _open_provider(
        &mut self,
        provider: Provider,
        request_id: String,
        generation: u64,
        revision: u64
    ) -> Message {
        let needs_connect = self._sessions.active().is_none_or(|session| {
            (session.conversation.connection_changed
                && !session.conversation.has_worker_in_flight_work())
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
        let from_conversation = self._catalog.is_from_conversation();
        let conversation = &mut self._sessions.active_mut().unwrap().conversation;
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
        let Some(owner) = self._sessions.active_owner() else {
            return _error(
                Some(request_id),
                "invalid_view_event",
                "error-invalid-view-event"
            );
        };
        let (child_before, result) = {
            let Some(session) = self._sessions.get_mut(owner).filter(|s| {
                s.conversation.open && revision > 0 && revision <= s.conversation.revision()
            }) else {
                return _error(
                    Some(request_id),
                    "invalid_view_event",
                    "error-invalid-view-event"
                );
            };
            let child_before = session.conversation.child_view();
            let result = session.conversation.view_event(view_id, event);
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
                self._catalog.open_switcher();
                return Message::ViewUpdated {
                    request_id,
                    generation,
                    view_id: "conversation".into(),
                    revision,
                    effect: NavigationEffect::Push {
                        view_id: "provider-switch".into(),
                        revision: self._catalog.revision(),
                        view: Box::new(self._catalog.publication())
                    },
                    view: None
                };
            }
            ConversationAction::UseDefaultDirectory => {
                let started = match crate::workspace_directory::allocate(&self._workspace_root) {
                    Ok(directory) => {
                        self._start_directory(directory);
                        true
                    }
                    Err(error) => {
                        self._sessions
                            .get_mut(owner)
                            .unwrap()
                            .conversation
                            .disconnected(&format!(
                                "A workspace directory could not be created: {error}"
                            ));
                        false
                    }
                };
                let conversation = &self._sessions.get(owner).unwrap().conversation;
                let effect = if started && self._catalog.is_root_open() {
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
                let (
                    has_executable,
                    connection_changed,
                    provider,
                    waiting_exit,
                    close_running,
                    selected
                ) = {
                    let session = self._sessions.get(owner).unwrap();
                    (
                        session.executable.is_some(),
                        session.conversation.connection_changed,
                        session.provider,
                        session.is_waiting_exit(),
                        session.is_running(),
                        session.selected.clone()
                    )
                };
                let needs_scan = if connection_changed {
                    self._catalog.is_dirty()
                } else {
                    !has_executable
                };
                if needs_scan {
                    if let Some(session) = self._sessions.get_mut(owner) {
                        session.conversation.discovering();
                    }
                    self._entry_connecting = true;
                    self._catalog.begin_scan();
                    let conversation = &self._sessions.get(owner).unwrap().conversation;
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
                            .get_mut(owner)
                            .unwrap()
                            .conversation
                            .reconnect_failed(error.message);
                    }
                    let conversation = &self
                        ._sessions
                        .active()
                        .expect("active session must exist after connect attempt")
                        .conversation;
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
                    let preferred = (!selected.session.directory.as_os_str().is_empty())
                        .then_some(selected.session.directory)
                        .or_else(|| {
                            self._sessions
                                .get(owner)
                                .and_then(|session| {
                                    session.conversation.context().directory.clone()
                                })
                                .filter(|dir| dir.is_absolute())
                        })
                        .or_else(|| {
                            self._configuration
                                .as_ref()
                                .and_then(|config| config.directory.clone())
                        });
                    let mut creation_error = None;
                    let directory = if locator.is_none() || preferred.is_some() {
                        match Self::_resolve_working_directory(&self._workspace_root, preferred) {
                            Ok(dir) => Some(dir),
                            Err(error) => {
                                creation_error = Some(error);
                                None
                            }
                        }
                    } else {
                        None
                    };
                    let Some(directory) = directory else {
                        let cached = self._recent_cache.get(&provider).cloned();
                        let session = self._sessions.get_mut(owner).unwrap();
                        if let Some(error) = creation_error {
                            session.conversation.disconnected(&format!(
                                "A workspace directory could not be created: {error}"
                            ));
                        } else {
                            session.conversation.choose_directory();
                            if let Some(entries) = cached {
                                session.conversation.seed_recent_history(entries);
                            }
                        }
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
                    let session = self._sessions.get_mut(owner).unwrap();
                    session.conversation.context_mut().directory = Some(directory.clone());
                    if let Some(saved) = &mut session.selected {
                        saved.session.directory = directory;
                    }
                    session.conversation.reconnecting();
                    session.worker_state = if waiting_exit {
                        if close_running {
                            self._effects.push(ChatEffect::CloseSession { owner });
                        }
                        SessionWorkerState::Restarting { initial: locator }
                    } else {
                        SessionWorkerState::PendingStart {
                            initial: locator,
                            restore_saved: false
                        }
                    };
                }
            }
            ConversationAction::LoadSetupRecent => {
                self._dispatch_active_commands();
                let promoted =
                    self._sessions.active_owner() != Some(owner) && self._catalog.is_root_open();
                let conversation = &self._sessions.active().unwrap().conversation;
                let effect = if promoted {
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
                    view: Some(conversation.publication_for("conversation"))
                };
            }
            ConversationAction::RetryState => {
                if let Err(error) = self._state.retry() {
                    self._sessions
                        .get_mut(owner)
                        .unwrap()
                        .conversation
                        .state_failed(error);
                }
            }
            ConversationAction::None => {}
        }

        let conversation = &self._sessions.get(owner).unwrap().conversation;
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
}

fn _proxy_test_target(action_id: &str) -> Option<Option<Provider>> {
    if action_id == "chat.test-proxy" {
        return Some(None);
    }
    let provider_id = action_id
        .strip_prefix("chat.")?
        .strip_suffix(".test-proxy")?;
    Provider::ALL
        .into_iter()
        .find(|provider| provider.id() == provider_id)
        .map(Some)
}
