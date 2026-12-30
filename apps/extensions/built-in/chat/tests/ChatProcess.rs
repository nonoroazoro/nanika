use super::ChatProcess;
use crate::chat_conversation::ChatConversation;
use crate::chat_effect::ChatEffect;
use crate::managed_session::{ManagedSession, SessionWorkerState};
use nanika_extension_chat::{ChatConfig, Provider, ProviderCapabilities, SessionState};
use nanika_protocol::{Message, PROTOCOL_NAME, ProtocolError};

fn _history_list(conversation: &ChatConversation) -> Box<nanika_protocol::ListView> {
    let nanika_protocol::View::List { list } = conversation.publication_for("history") else {
        panic!("expected history list view");
    };
    list
}

fn _test_request_id(message: &Message) -> Option<String> {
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

trait _ChatProcessTestExt {
    fn handle(&mut self, message: Message);
    fn active_owner(&self) -> Option<u64>;
    fn effects(&self) -> &[ChatEffect];
    fn effects_mut(&mut self) -> &mut Vec<ChatEffect>;
    fn flush_for_test(&mut self);
    fn active_conversation(&self) -> Option<&ChatConversation>;
    fn active_conversation_mut(&mut self) -> Option<&mut ChatConversation>;
    fn active_session(&self) -> Option<&ManagedSession>;
    fn session(&self, owner: u64) -> Option<&ManagedSession>;
    fn session_count(&self) -> usize;
    fn provider(&self) -> Provider;
    fn state(&self) -> &SessionState;
    fn configuration(&self) -> Option<&ChatConfig>;
    fn providers_revision(&self) -> u64;
    fn providers_list(&self) -> Box<nanika_protocol::ListView>;
    fn providers_scanning(&self) -> bool;
    fn providers_discovery_pending(&self) -> bool;
    fn set_installations(
        &mut self,
        installations: Vec<nanika_extension_chat::ProviderInstallation>
    );
    fn providers_root_open(&self) -> bool;
    fn open_providers_root(&mut self);
    fn has_background_work(&self) -> bool;
    fn connect_provider_for_test(&mut self, provider: Provider) -> Result<(), ProtocolError>;
    fn park_active_for_test(&mut self) -> Option<u64>;
    fn insert_test_session(
        &mut self,
        provider: Provider,
        conversation: ChatConversation,
        worker_state: SessionWorkerState,
        connection_settings: Option<nanika_extension_chat::ProviderSettings>
    ) -> u64;
    fn activate_session_for_test(&mut self, owner: u64);
}

impl _ChatProcessTestExt for ChatProcess {
    fn handle(&mut self, message: Message) {
        match message {
            Message::StateResponse {
                request_id,
                response
            } => self.state_response(&request_id, response),
            Message::ConfigurationChanged {
                request_id,
                configuration
            } => self.configuration_changed(request_id, configuration),
            Message::Query {
                request_id,
                generation,
                ..
            } => self.query(request_id, generation),
            Message::Invoke {
                request_id,
                generation,
                entry_id,
                action_id
            } => self.invoke(request_id, generation, entry_id, action_id),
            Message::ViewEvent {
                request_id,
                generation,
                view_id,
                revision,
                event
            } => self.view_event(request_id, generation, view_id, revision, event),
            Message::ViewClose {
                request_id,
                view_id
            } => self.view_close(request_id, view_id),
            Message::TextRead {
                request_id,
                generation,
                view_id,
                read
            } => self.text_read(request_id, generation, view_id, read),
            Message::Refresh {
                request_id,
                generation
            } => self.refresh(request_id, generation),
            Message::PrepareEntries { .. } | Message::Cancel { .. } => {}
            other => {
                let request_id = _test_request_id(&other);
                self._flush(Some(Message::Error {
                    request_id,
                    error: ProtocolError::new(
                        "unsupported_message",
                        nanika_protocol::message("error-unsupported-message", [])
                    )
                }));
            }
        }
    }

    fn active_owner(&self) -> Option<u64> {
        self._sessions.active_owner()
    }

    fn effects(&self) -> &[ChatEffect] {
        &self._effects
    }

    fn effects_mut(&mut self) -> &mut Vec<ChatEffect> {
        &mut self._effects
    }

    fn flush_for_test(&mut self) {
        self._flush(None);
    }

    fn active_conversation(&self) -> Option<&ChatConversation> {
        self._sessions.active().map(|session| &session.conversation)
    }

    fn active_conversation_mut(&mut self) -> Option<&mut ChatConversation> {
        self._sessions
            .active_mut()
            .map(|session| &mut session.conversation)
    }

    fn active_session(&self) -> Option<&ManagedSession> {
        self._sessions.active()
    }

    fn session(&self, owner: u64) -> Option<&ManagedSession> {
        self._sessions.get(owner)
    }

    fn session_count(&self) -> usize {
        self._sessions.owners().len()
    }

    fn provider(&self) -> Provider {
        self._sessions
            .active()
            .map(|session| session.provider)
            .unwrap_or(Provider::Codex)
    }

    fn state(&self) -> &SessionState {
        &self._state
    }

    fn configuration(&self) -> Option<&ChatConfig> {
        self._configuration.as_ref()
    }

    fn providers_revision(&self) -> u64 {
        self._catalog.revision()
    }

    fn providers_list(&self) -> Box<nanika_protocol::ListView> {
        let nanika_protocol::View::List { list } = self._catalog.publication() else {
            panic!("expected provider list view");
        };
        list
    }

    fn providers_scanning(&self) -> bool {
        self.providers_list().empty_loading.is_some()
    }

    fn providers_discovery_pending(&self) -> bool {
        self._catalog.discovery_pending()
    }

    fn set_installations(
        &mut self,
        installations: Vec<nanika_extension_chat::ProviderInstallation>
    ) {
        let before = self._effects.len();
        self._catalog.begin_scan();
        self.on_discovery_started(999_999);
        self.on_discovered(999_999, Ok(installations));
        self._effects.truncate(before);
    }

    fn providers_root_open(&self) -> bool {
        self._catalog.is_root_open()
    }

    fn open_providers_root(&mut self) {
        self._catalog.open_root();
    }

    fn has_background_work(&self) -> bool {
        self._sessions.has_background_work()
    }

    fn connect_provider_for_test(&mut self, provider: Provider) -> Result<(), ProtocolError> {
        let result = self._connect_provider(provider);
        self._flush(None);
        result
    }

    fn park_active_for_test(&mut self) -> Option<u64> {
        let owner = self._sessions.active_owner();
        self._sessions.park_active(&mut self._effects);
        self._flush(None);
        owner
    }

    fn insert_test_session(
        &mut self,
        provider: Provider,
        conversation: ChatConversation,
        worker_state: SessionWorkerState,
        connection_settings: Option<nanika_extension_chat::ProviderSettings>
    ) -> u64 {
        let owner = self._sessions.allocate_owner();
        self._sessions.insert_active(
            owner,
            ManagedSession {
                provider,
                conversation,
                selected: None,
                executable: None,
                connection_settings,
                worker_state
            }
        );
        owner
    }

    fn activate_session_for_test(&mut self, owner: u64) {
        if let Some(session) = self._sessions.remove(owner) {
            self._sessions.insert_active(owner, session);
        }
    }
}

fn _effect_take<T>(
    process: &mut ChatProcess,
    mut match_fn: impl FnMut(&ChatEffect) -> bool,
    extract: impl FnOnce(ChatEffect) -> T
) -> Option<T> {
    let index = process.effects().iter().position(&mut match_fn)?;
    Some(extract(process.effects_mut().remove(index)))
}

fn _take_reply(process: &mut ChatProcess) -> Option<Message> {
    _effect_take(
        process,
        |effect| {
            matches!(
                effect,
                ChatEffect::SendMessage(message)
                    if !matches!(
                        message,
                        Message::StateRequest { .. }
                            | Message::BackgroundWorkChanged { .. }
                            | Message::ViewsChanged { .. }
                    )
            )
        },
        |effect| match effect {
            ChatEffect::SendMessage(message) => message,
            _ => unreachable!()
        }
    )
}

fn _handle(process: &mut ChatProcess, message: Message) -> Option<Message> {
    process.handle(message);
    _take_reply(process)
}

fn _take_state_request(process: &mut ChatProcess) -> Option<Message> {
    _effect_take(
        process,
        |effect| {
            matches!(
                effect,
                ChatEffect::SendMessage(Message::StateRequest { .. })
            )
        },
        |effect| match effect {
            ChatEffect::SendMessage(message) => message,
            _ => unreachable!()
        }
    )
}

fn _take_work_notice(process: &mut ChatProcess) -> Option<Message> {
    _effect_take(
        process,
        |effect| {
            matches!(
                effect,
                ChatEffect::SendMessage(Message::BackgroundWorkChanged { .. })
            )
        },
        |effect| match effect {
            ChatEffect::SendMessage(message) => message,
            _ => unreachable!()
        }
    )
}

fn _take_views_notice(process: &mut ChatProcess) -> Option<Message> {
    _effect_take(
        process,
        |effect| {
            matches!(
                effect,
                ChatEffect::SendMessage(Message::ViewsChanged { .. })
            )
        },
        |effect| match effect {
            ChatEffect::SendMessage(message) => message,
            _ => unreachable!()
        }
    )
}

fn _take_discovery(process: &mut ChatProcess) -> Option<ChatConfig> {
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::StartDiscovery(_)),
        |effect| match effect {
            ChatEffect::StartDiscovery(config) => config,
            _ => unreachable!()
        }
    )
}

fn _take_session_start(
    process: &mut ChatProcess
) -> Option<(
    nanika_platform::ResolvedExecutable,
    std::path::PathBuf,
    Option<nanika_extension_chat::session::SessionLocator>
)> {
    let active = process.active_owner()?;
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::StartSession { owner, .. } if *owner == active),
        |effect| match effect {
            ChatEffect::StartSession {
                executable,
                directory,
                initial,
                ..
            } => (executable, directory, initial),
            _ => unreachable!()
        }
    )
}

fn _take_background_start(
    process: &mut ChatProcess
) -> Option<(
    u64,
    Provider,
    nanika_platform::ResolvedExecutable,
    std::path::PathBuf,
    Option<nanika_extension_chat::session::SessionLocator>
)> {
    let active = process.active_owner();
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::StartSession { owner, .. } if Some(*owner) != active),
        |effect| match effect {
            ChatEffect::StartSession {
                owner,
                provider,
                executable,
                directory,
                initial,
                ..
            } => (owner, provider, executable, directory, initial),
            _ => unreachable!()
        }
    )
}

fn _take_session_command(
    process: &mut ChatProcess
) -> Option<nanika_extension_chat::session::SessionCommand> {
    let active = process.active_owner()?;
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::SendCommand { owner, .. } if *owner == active),
        |effect| match effect {
            ChatEffect::SendCommand { command, .. } => command,
            _ => unreachable!()
        }
    )
}

fn _take_background_command(
    process: &mut ChatProcess
) -> Option<(u64, nanika_extension_chat::session::SessionCommand)> {
    let active = process.active_owner();
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::SendCommand { owner, .. } if Some(*owner) != active),
        |effect| match effect {
            ChatEffect::SendCommand { owner, command } => (owner, command),
            _ => unreachable!()
        }
    )
}

fn _take_history_request(
    process: &mut ChatProcess
) -> Option<(u64, nanika_extension_chat::session::SessionCommand)> {
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::RequestHistory { .. }),
        |effect| match effect {
            ChatEffect::RequestHistory { owner, command } => (owner, command),
            _ => unreachable!()
        }
    )
}

fn _take_session_close(process: &mut ChatProcess) -> bool {
    let Some(active) = process.active_owner() else {
        return false;
    };
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::CloseSession { owner } if *owner == active),
        |_| ()
    )
    .is_some()
}

fn _take_history_close(process: &mut ChatProcess) -> bool {
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::CloseHistory),
        |_| ()
    )
    .is_some()
}

fn _take_history_transfer(process: &mut ChatProcess) -> Option<(u64, u64)> {
    _effect_take(
        process,
        |effect| matches!(effect, ChatEffect::TransferHistoryOwner { .. }),
        |effect| match effect {
            ChatEffect::TransferHistoryOwner { previous, current } => (previous, current),
            _ => unreachable!()
        }
    )
}

fn _send_active_event(
    process: &mut ChatProcess,
    event: nanika_extension_chat::session::SessionEvent
) {
    let owner = process.active_owner().unwrap();
    process.on_session_event(owner, event);
}

fn _send_active_closed(process: &mut ChatProcess, error: Option<&str>) {
    let owner = process.active_owner().unwrap();
    process.on_session_closed(owner, error);
}

fn _test_executable() -> nanika_platform::ResolvedExecutable {
    nanika_platform::ResolvedExecutable {
        candidate: nanika_platform::ExecutableCandidate::inspect(&std::env::current_exe().unwrap())
            .unwrap(),
        search_path: Default::default()
    }
}

fn _init_process(configuration: nanika_protocol::ExtensionConfiguration) -> ChatProcess {
    let mut process = ChatProcess::default();
    process.initialize(ChatConfig::from_configuration(&configuration));
    process
}

#[test]
fn explicit_new_after_failed_startup_creates_without_replaying_the_saved_locator() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "missing-rollout".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert_eq!(
        _take_session_start(&mut process).unwrap().2,
        Some(saved.session.clone())
    );
    _send_active_closed(
        &mut process,
        Some("no rollout found for thread id missing-rollout")
    );
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert!(
        conversation
            .actions
            .iter()
            .any(|action| action.id == "new" && action.enabled)
    );
    assert!(_send_enabled(&process));
    process
        .active_conversation_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::ActionInvoked {
            binding: conversation.binding,
            submission_id: 1.try_into().unwrap(),
            action_id: "new".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        })
        .unwrap();
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
    assert!(
        process
            .active_session()
            .unwrap()
            .selected
            .as_ref()
            .unwrap()
            .session
            .session_id
            .is_empty()
    );
    let new_dir = process
        .active_conversation()
        .unwrap()
        .context()
        .directory
        .clone()
        .expect("new conversation should receive a fresh temporary directory");
    assert_ne!(new_dir, saved.session.directory);
    assert_eq!(new_dir.parent(), Some(process.workspace_root()));
    assert!(crate::workspace_directory::is_owned(
        process.workspace_root(),
        &new_dir
    ));
    assert!(!new_dir.exists());
    assert!(_send_enabled(&process));
}

#[test]
fn incomplete_creation_does_not_save_an_unpersisted_native_thread() {
    let mut process = _ready_codex();
    let previous = process.state().saved.clone();
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::CreationIncomplete {
            locator: nanika_extension_chat::session::SessionLocator {
                session_id: "unpersisted".into(),
                directory: std::env::temp_dir()
            },
            error: "Model catalog unavailable".into()
        }
    );
    assert!(_take_state_request(&mut process).is_none());
    assert_eq!(process.state().saved, previous);
    assert!(_send_enabled(&process));
}

#[test]
fn startup_failure_reconnects_the_saved_native_id_instead_of_creating_a_conversation() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "saved-before-startup-failure".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert_eq!(
        _take_session_start(&mut process).unwrap().2,
        Some(saved.session.clone())
    );
    _send_active_closed(
        &mut process,
        Some("Connection reset before restore confirmation.")
    );
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 1);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert_eq!(
        _take_session_start(&mut process).unwrap().2,
        Some(saved.session)
    );
    assert!(_take_session_command(&mut process).is_none());
}

#[test]
fn unavailable_replacement_preserves_input_authority_content_and_saved_locator() {
    let mut process = _ready_codex();
    let saved = process.state().saved.clone();
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    process
        .active_conversation_mut()
        .unwrap()
        .failed("connection reset by peer");
    process.set_installations(Vec::new());
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 2);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert_eq!(after.transcript.count, before.transcript.count + 1);
    assert_eq!(
        _transcript_messages(&process).last().unwrap().role,
        nanika_protocol::ConversationMessageRole::System
    );
    assert!(matches!(
        after.operation.unwrap().state,
        nanika_protocol::ConversationOperationState::Failed { .. }
    ));
    assert_eq!(process.state().saved, saved);
    assert!(!_take_session_close(&mut process));
    assert!(_take_session_start(&mut process).is_none());
    assert!(_take_state_request(&mut process).is_none());
    assert!(_send_enabled(&process));
    assert!(!process.has_background_work());
}

#[test]
fn in_place_replacement_preserves_binding_and_waits_for_the_old_worker_to_close() {
    let mut process = _ready_codex();
    let saved = process.state().saved.clone().unwrap();
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    process
        .active_conversation_mut()
        .unwrap()
        .failed("connection reset by peer");
    let revision = process.active_conversation().unwrap().revision();
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    let reply = _recover(&mut process, 2);
    let Message::ViewUpdated {
        view: Some(nanika_protocol::View::Conversation {
            conversation: after
        }),
        revision: next,
        effect,
        ..
    } = reply
    else {
        panic!()
    };
    assert!(matches!(effect, nanika_protocol::NavigationEffect::None));
    assert_eq!(before.binding, after.binding);
    assert!(next > revision);
    assert!(_take_session_close(&mut process));
    assert!(_take_state_request(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
    _send_active_closed(&mut process, None);
    assert_eq!(
        _take_session_start(&mut process).unwrap().2,
        Some(saved.session)
    );
    assert!(_take_session_command(&mut process).is_none());
}

#[test]
fn failed_worker_cleanup_does_not_start_a_competing_writer_or_discard_the_saved_session() {
    let mut process = _ready_codex();
    let saved = process.state().saved.clone().unwrap();
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    process
        .active_conversation_mut()
        .unwrap()
        .failed("connection reset by peer");
    let before = process.active_conversation().unwrap().publication();
    _recover(&mut process, 2);
    assert!(_take_session_close(&mut process));
    assert!(_take_state_request(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
    _send_active_closed(&mut process, Some("agent process tree cleanup timed out"));
    assert!(_take_session_start(&mut process).is_none());
    assert!(_take_session_command(&mut process).is_none());
    assert!(_send_enabled(&process));
    assert_eq!(
        process.state().saved.as_ref().unwrap().session,
        saved.session
    );
    let nanika_protocol::View::Conversation {
        conversation: before
    } = before
    else {
        panic!()
    };
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(before.binding, after.binding);
    assert!(after.transcript.count >= before.transcript.count);
    assert_eq!(
        _transcript_messages(&process).last().unwrap().role,
        nanika_protocol::ConversationMessageRole::System
    );
}

#[test]
fn accepted_work_notices_survive_hidden_views_and_settle_without_navigation() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_extension_chat::{ProviderSessionSnapshot, ProviderTurnOutcome};
    use nanika_protocol::ConversationEvent;
    let mut process = ChatProcess::default();
    let mut conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    conversation.receive(SessionEvent::Created(
        Box::new(ProviderSessionSnapshot::new("native")),
        std::env::temp_dir(),
        Vec::new()
    ));
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: conversation.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Run a task".into()
        })
        .unwrap();
    let owner = process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Running,
        None
    );
    process.flush_for_test();
    assert_eq!(
        _take_work_notice(&mut process),
        Some(Message::BackgroundWorkChanged { active: true })
    );
    process.active_conversation_mut().unwrap().open = false;
    assert!(_take_work_notice(&mut process).is_none());
    assert!(_take_views_notice(&mut process).is_none());
    process.on_session_event(
        owner,
        SessionEvent::Finished {
            submission: 1,
            result: Ok(ProviderTurnOutcome::Completed)
        }
    );
    assert_eq!(
        _take_work_notice(&mut process),
        Some(Message::BackgroundWorkChanged { active: false })
    );
    assert!(_take_work_notice(&mut process).is_none());
    assert!(_take_views_notice(&mut process).is_none());
}

#[path = "support/configuration.rs"]
mod configuration;

#[test]
fn changed_provider_settings_suspend_old_connection_and_restoring_them_keeps_it() {
    use nanika_extension_chat::ChatConfig;
    use nanika_extension_chat::session::SessionEvent;
    let original = configuration::configuration();
    let config = ChatConfig::from_configuration(&original);
    let codex_settings = config
        .providers
        .iter()
        .find(|provider| provider.provider == Provider::Codex)
        .cloned();
    let mut process = _init_process(original.clone());
    let mut conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    conversation.receive(SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "retained"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    let owner = process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Running,
        codex_settings
    );
    process._sessions.get_mut(owner).unwrap().executable = Some(_test_executable());
    assert!(_send_enabled(&process));
    let mut changed = original.clone().into_values();
    changed.insert("chat.codex.executable".into(), "/custom/codex".into());
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "change-executable".into(),
                configuration: nanika_protocol::ExtensionConfiguration::new(changed)
            }
        ),
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(_send_enabled(&process));
    assert!(!_take_session_close(&mut process));
    assert!(_take_session_start(&mut process).is_none());
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "restore".into(),
                configuration: original
            }
        ),
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(_send_enabled(&process));
    assert!(!_take_session_close(&mut process));
}

#[test]
fn replacement_waits_for_terminal_event_and_ignores_old_worker_updates() {
    use nanika_extension_chat::session::SessionEvent;
    let mut process = ChatProcess::default();
    let mut conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    conversation.context_mut().directory = Some(std::env::temp_dir());
    let owner = process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Restarting { initial: None },
        None
    );
    process._sessions.get_mut(owner).unwrap().executable = Some(_test_executable());
    let revision = process.active_conversation().unwrap().revision();
    assert!(_take_work_notice(&mut process).is_none());
    process.on_session_event(
        owner,
        SessionEvent::Failed {
            operation: "old-worker",
            error: "late failure".into()
        }
    );
    assert_eq!(process.active_conversation().unwrap().revision(), revision);
    process.on_session_closed(owner, None);
    assert!(!process.active_session().unwrap().is_restarting());
    assert!(_take_session_start(&mut process).is_some());
    assert!(!process.has_effects());
}

#[test]
fn invalid_overrides_do_not_block_other_live_settings() {
    let mut process = _init_process(configuration::configuration());
    let mut values = configuration::configuration().into_values();
    values.insert("chat.proxy".into(), "unsupported://host".into());
    values.insert("chat.codex.executable".into(), "codex".into());
    values.insert("chat.antigravity.enabled".into(), false.into());
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "good".into(),
                configuration: nanika_protocol::ExtensionConfiguration::new(values)
            }
        ),
        Some(Message::ConfigurationApplied { request_id }) if request_id == "good"
    ));
    assert!(
        !process
            .configuration()
            .unwrap()
            .providers
            .iter()
            .find(|provider| provider.provider == nanika_extension_chat::Provider::Antigravity)
            .unwrap()
            .enabled
    );
}

#[test]
fn protocol_admission_and_reinitialization_fail_explicitly_without_state_loss() {
    use std::io::{Cursor, Write};
    use std::sync::{Arc, Mutex};

    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);
    impl Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut input = Vec::new();
    for frame in [
        Message::Refresh {
            request_id: "early".into(),
            generation: 1
        },
        Message::Initialize {
            request_id: "bad-proto".into(),
            protocol: "unsupported".into(),
            configuration: configuration::configuration()
        },
        Message::Initialize {
            request_id: "init".into(),
            protocol: PROTOCOL_NAME.into(),
            configuration: configuration::configuration()
        },
        Message::Initialize {
            request_id: "reinit".into(),
            protocol: PROTOCOL_NAME.into(),
            configuration: configuration::configuration()
        },
        Message::Invoke {
            request_id: "unavailable".into(),
            generation: 1,
            entry_id: "chat".into(),
            action_id: "send".into()
        }
    ] {
        nanika_protocol::write_frame(&mut input, &frame).unwrap();
    }

    let output_bytes = Arc::new(Mutex::new(Vec::new()));
    let resolver = nanika_platform::ExecutableResolver {
        home: std::env::temp_dir(),
        shell: None,
        search_path: Default::default(),
        path_extensions: Default::default()
    };
    nanika_extension_sdk::ExtensionRuntime::run_with_io(
        Cursor::new(input),
        SharedBuffer(Arc::clone(&output_bytes)),
        crate::ChatExtension::with_resolver(resolver)
    )
    .unwrap();

    let raw = output_bytes.lock().unwrap().clone();
    let mut reader = Cursor::new(raw);
    let mut replies = Vec::new();
    while let Some(message) = nanika_protocol::read_frame(&mut reader).unwrap() {
        replies.push(message);
    }
    assert!(matches!(
        &replies[0],
        Message::Error { request_id: Some(id), error }
            if id == "early" && error.code == "not_initialized"
    ));
    assert!(matches!(
        &replies[1],
        Message::Error { request_id: Some(id), error }
            if id == "bad-proto" && error.code == "unsupported_protocol"
    ));
    assert!(matches!(
        &replies[2],
        Message::Initialized { request_id, .. } if request_id == "init"
    ));
    assert!(matches!(
        &replies[3],
        Message::Error { request_id: Some(id), error }
            if id == "reinit" && error.code == "already_initialized"
    ));
    assert!(matches!(
        &replies[4],
        Message::Error { request_id: Some(id), error }
            if id == "unavailable" && error.code == "unsupported_message"
    ));
}

#[test]
fn configuration_replacement_discards_old_results_but_unchanged_defaults_preserve_active_scan() {
    let mut process = _opened();
    assert!(_take_discovery(&mut process).is_some());
    process.on_discovery_started(1);
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "invalid".into(),
            configuration: Default::default()
        }
    );
    assert!(process.providers_discovery_pending());
    let mut replacement_values = configuration::configuration().into_values();
    replacement_values.insert("chat.codex.executable".into(), "/custom/codex".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "replace".into(),
            configuration: nanika_protocol::ExtensionConfiguration::new(replacement_values)
        }
    );
    assert!(_take_discovery(&mut process).is_some());
    assert!(_take_views_notice(&mut process).is_some());
    process.on_discovery_started(2);
    let revision = process.providers_revision();
    process.on_discovered(1, Err(std::io::Error::other("obsolete")));
    assert_eq!(process.providers_revision(), revision);
    assert!(process.providers_scanning());
    process.on_discovered(2, Ok(Vec::new()));
    assert!(!process.providers_scanning());
    assert_ne!(
        process.providers_list().empty_title,
        nanika_protocol::message("provider-discovery-failed", [])
    );
    assert!(matches!(
        _take_views_notice(&mut process),
        Some(Message::ViewsChanged { .. })
    ));
    assert!(_take_views_notice(&mut process).is_none());
}

#[test]
fn closing_presentation_keeps_scan_authority_without_publishing_hidden_updates() {
    let mut process = _opened();
    _take_discovery(&mut process).unwrap();
    process.on_discovery_started(1);
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewClose {
                request_id: "close".into(),
                view_id: "providers".into()
            }
        ),
        Some(Message::ViewClosed { .. })
    ));
    assert!(process.providers_discovery_pending());
    process.on_discovered(
        1,
        Ok(vec![nanika_extension_chat::ProviderInstallation {
            provider: nanika_extension_chat::Provider::Codex,
            executable: None,
            configured_path: None,
            detection: nanika_extension_chat::ProviderDetection::Disabled
        }])
    );
    assert_eq!(process.providers_list().sections[0].items.len(), 1);
    assert!(!process.providers_scanning());
    assert!(_take_views_notice(&mut process).is_none());
}

#[test]
fn changed_provider_content_rejects_old_collection_events_and_empty_ranges_remain_valid() {
    use nanika_protocol::{View, ViewEvent};
    let mut process = _opened();
    let old = process.providers_list();
    process.on_discovery_started(1);
    process.on_discovered(1, Ok(Vec::new()));
    let providers_revision = process.providers_revision();
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "stale-selection".into(),
                generation: 1,
                view_id: "providers".into(),
                revision: providers_revision,
                event: ViewEvent::SelectionChanged {
                    collection_id: old.collection_id,
                    index: 0
                }
            }
        ),
        Some(Message::Error { .. })
    ));
    let providers_revision = process.providers_revision();
    let search_reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "search".into(),
            generation: 1,
            view_id: "providers".into(),
            revision: providers_revision,
            event: ViewEvent::SearchChanged {
                text: "no matching provider".into(),
                minimum_items: 1.try_into().unwrap()
            }
        }
    );
    let Some(Message::ViewUpdated {
        view: Some(view), ..
    }) = search_reply
    else {
        panic!()
    };
    view.validate().unwrap();
    let View::List { list } = &view else { panic!() };
    assert_eq!(list.total(), 0);
    let event = ViewEvent::ListRangeChanged {
        collection_id: list.collection_id.clone(),
        offset: 0,
        count: 10.try_into().unwrap()
    };
    let providers_revision = process.providers_revision();
    let range_reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "range".into(),
            generation: 1,
            view_id: "providers".into(),
            revision: providers_revision,
            event: event.clone()
        }
    );
    assert!(matches!(
        range_reply,
        Some(Message::ViewUpdated { view: Some(_), .. })
    ));
    event.validate_response(Some(&view)).unwrap();
}

fn _opened() -> ChatProcess {
    let mut process = _init_process(configuration::configuration());
    assert!(
        _handle(
            &mut process,
            Message::Invoke {
                request_id: "open".into(),
                generation: 1,
                entry_id: "chat".into(),
                action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
            }
        )
        .is_none()
    );
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let Some(Message::Result {
        effect: nanika_protocol::NavigationEffect::Push { view, .. },
        ..
    }) = _take_reply(&mut process)
    else {
        panic!("Chat entry must open its provider view")
    };
    view.validate().unwrap();
    process
}

#[test]
fn history_uses_a_child_route_and_closing_it_preserves_the_native_conversation() {
    let mut process = _init_process(configuration::configuration());
    let mut conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    conversation.receive(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "native"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    let binding = conversation.binding().to_owned();
    let revision = conversation.revision();
    let owner = process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Running,
        None
    );
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: binding.clone(),
                    submission_id: 1.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    )
    .unwrap();
    let Message::ViewUpdated {
        revision: response_revision,
        effect:
            nanika_protocol::NavigationEffect::Push {
                ref view_id,
                revision: child_revision,
                ..
            },
        view: Some(nanika_protocol::View::Conversation { .. }),
        ..
    } = response
    else {
        panic!("expected history push with updated parent conversation")
    };
    assert_eq!(view_id, "history");
    assert!(response_revision > revision);
    assert_eq!(child_revision, response_revision);
    assert!(_take_history_request(&mut process).is_some());
    process.on_session_event(
        owner,
        nanika_extension_chat::session::SessionEvent::History(Ok(Box::new(
            nanika_extension_chat::ProviderHistoryPage::new(vec![])
        )))
    );
    _handle(
        &mut process,
        Message::ViewClose {
            request_id: "escape".into(),
            view_id: "history".into()
        }
    );
    // The retained parent can receive input before its resumed publication arrives.
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "history-again".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: response_revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    )
    .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Push { .. },
            view: Some(nanika_protocol::View::Conversation { .. }),
            ..
        }
    ));
    assert!(_take_history_request(&mut process).is_some());
    process.on_session_event(
        owner,
        nanika_extension_chat::session::SessionEvent::History(Ok(Box::new(
            serde_json::from_value(serde_json::json!({
                "sessions": [{"sessionId": "restored", "cwd": "/tmp", "title": "Restored"}]
            }))
            .unwrap()
        )))
    );
    let conversation = process.active_conversation().unwrap();
    let history_revision = conversation.revision();
    let nanika_protocol::View::List { list } = conversation.publication() else {
        panic!()
    };
    let item = list.sections[0].items[0].id.clone();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "load".into(),
            generation: 1,
            view_id: "history".into(),
            revision: history_revision,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some(item),
                action_id: "load".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    )
    .unwrap();
    assert!(matches!(response, Message::ViewUpdated {
        revision, effect: nanika_protocol::NavigationEffect::Promote { ref view_id }, view: None, ..
    } if revision == history_revision && view_id == "conversation"));
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Loading {
            session: "restored".into()
        }
    );
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Loaded {
            metadata: Vec::new(),
            directory: std::env::temp_dir(),
            session: "restored".into(),
            result: Ok(Box::new(
                nanika_extension_chat::ProviderSessionSnapshot::default()
            ))
        }
    );
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "restored".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Invalidated
        }
    )
    .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::None,
            view: Some(nanika_protocol::View::Conversation { .. }),
            ..
        }
    ));
    _handle(
        &mut process,
        Message::ViewClose {
            request_id: "back".into(),
            view_id: "history".into()
        }
    );
    let conversation = process.active_conversation().unwrap();
    assert!(conversation.open);
    assert!(conversation.child_view().is_none());
    assert!(matches!(
        conversation.publication(),
        nanika_protocol::View::Conversation { .. }
    ));
}

#[test]
fn startup_waits_for_state_and_restores_saved_native_directory() {
    // A deleted new-session preference must not block an existing native workspace.
    let missing =
        std::env::temp_dir().join(format!("nanika-missing-directory-{}", std::process::id()));
    assert!(!missing.exists());
    let mut process = _codex_open_in(missing);
    assert!(_take_session_start(&mut process).is_none());
    let id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "saved-native".into();
    saved.session.directory = std::env::temp_dir();
    assert!(
        _handle(
            &mut process,
            Message::StateResponse {
                request_id: id,
                response: nanika_protocol::ExtensionStateResponse::Read {
                    schema_version: 1,
                    revision: 4,
                    value: serde_json::json!({"selectedSession": saved})
                }
            }
        )
        .is_none()
    );
    let (_, directory, locator) = _take_session_start(&mut process).unwrap();
    assert_eq!(directory, saved.session.directory);
    assert_eq!(locator, Some(saved.session));
    assert!(_take_session_start(&mut process).is_none());
}

#[test]
fn native_creation_requires_a_directory_after_confirming_no_saved_selection() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_none());
    assert!(_take_state_request(&mut process).is_none());
    assert!(_send_enabled(&process));
    assert!(!process.active_session().unwrap().is_running());
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    conversation.validate().unwrap();
    let setup = conversation.setup.unwrap();
    assert_eq!(setup.primary_action_id, "use-default-directory");

    assert!(conversation.metadata.is_empty());
    assert!(
        !conversation
            .actions
            .iter()
            .any(|action| action.id == "recover")
    );
    assert!(
        process
            .active_conversation()
            .unwrap()
            .context()
            .directory
            .is_none()
    );
}

#[test]
fn default_directory_starts_only_after_explicit_choice_and_rejects_duplicate_submission() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_none());
    let conversation = process.active_conversation().unwrap();
    let nanika_protocol::View::Conversation { conversation: view } = conversation.publication()
    else {
        panic!()
    };
    let binding = view.binding.clone();
    let revision = conversation.revision();
    let event = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding: binding.clone(),
            submission_id: 1.try_into().unwrap(),
            action_id: "use-default-directory".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "default".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: event.clone()
            }
        ),
        Some(Message::ViewUpdated { .. })
    ));
    let (_, directory, locator) = _take_session_start(&mut process).unwrap();
    assert!(directory.is_absolute() && !directory.exists());
    assert!(crate::workspace_directory::is_owned(
        process.workspace_root(),
        &directory
    ));
    assert!(locator.is_none());
    assert_eq!(
        process
            .active_session()
            .unwrap()
            .selected
            .as_ref()
            .unwrap()
            .session
            .directory,
        directory
    );
    let conversation = process.active_conversation().unwrap();
    let nanika_protocol::View::Conversation {
        conversation: after
    } = conversation.publication()
    else {
        panic!()
    };
    after.validate().unwrap();
    assert_eq!(after.binding, binding);
    assert!(after.setup.is_none());
    let revision = conversation.revision();
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "duplicate".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event
            }
        ),
        Some(Message::Error { .. })
    ));
    assert!(_take_session_start(&mut process).is_none());
    _send_active_closed(
        &mut process,
        Some("Connection reset before a native ID was returned")
    );
    let conversation = process.active_conversation().unwrap();
    let revision = conversation.revision();
    let retry = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding,
            submission_id: 2.try_into().unwrap(),
            action_id: "recover".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "retry-default".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: retry
            }
        ),
        Some(Message::ViewUpdated { .. })
    ));
    let (_, retried_directory, locator) = _take_session_start(&mut process).unwrap();
    assert_eq!(retried_directory, directory);
    assert!(locator.is_none());
}

#[test]
fn chosen_project_directory_connects_after_configuration_apply_without_rebinding_input() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    let mut values = configuration::configuration().into_values();
    let directory = std::env::temp_dir();
    values.insert("chat.directory".into(), serde_json::json!([directory]));
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "choose".into(),
                configuration: nanika_protocol::ExtensionConfiguration::new(values)
            }
        ),
        Some(Message::ConfigurationApplied { .. })
    ));
    let (_, requested, locator) = _take_session_start(&mut process).unwrap();
    assert_eq!(requested, directory);
    assert!(locator.is_none());
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(after.binding, before.binding);
    assert!(after.setup.is_none());
    after.validate().unwrap();
    assert!(!after.metadata.is_empty());
}

#[test]
fn directory_setup_does_not_start_the_previous_provider_after_disabling_it() {
    let mut process = _codex_open_with_directory(None);
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let mut values = configuration::configuration().into_values();
    values.insert(
        "chat.directory".into(),
        serde_json::json!([std::env::temp_dir()])
    );
    values.insert("chat.codex.enabled".into(), false.into());
    process.handle(Message::ConfigurationChanged {
        request_id: "disabled".into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(values)
    });
    assert!(_take_session_start(&mut process).is_none());
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    conversation.validate().unwrap();
    assert!(conversation.setup.is_none());
    assert!(
        !conversation
            .actions
            .iter()
            .any(|action| action.id == "use-default-directory")
    );
}

#[test]
fn native_selection_persists_the_confirmed_directory_with_its_session_id() {
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let (_, requested, _) = _take_session_start(&mut process).unwrap();
    let confirmed = std::env::temp_dir();
    assert_ne!(requested, confirmed);
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Created(
            Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
                "native-confirmed"
            )),
            confirmed.clone(),
            Vec::new()
        )
    );
    if let Some(session_id) = process
        .active_conversation()
        .and_then(|c| c.native_session())
        .map(str::to_owned)
    {
        let locator = nanika_extension_chat::session::SessionLocator {
            session_id,
            directory: confirmed.clone()
        };
        _send_active_event(
            &mut process,
            nanika_extension_chat::session::SessionEvent::Resumable { locator }
        );
    }

    let Some(Message::StateRequest {
        request_id,
        request: nanika_protocol::ExtensionStateRequest::Replace { value, .. }
    }) = _take_state_request(&mut process)
    else {
        panic!("selection was not persisted")
    };
    assert_eq!(
        value["selectedSession"]["session"]["sessionId"],
        "native-confirmed"
    );
    assert_eq!(
        value["selectedSession"]["session"]["directory"],
        serde_json::json!(confirmed)
    );
    assert!(_send_enabled(&process));
    process.handle(Message::StateResponse {
        request_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(_send_enabled(&process));
    assert_eq!(
        process.active_conversation().unwrap().context().directory,
        Some(confirmed)
    );
}

#[test]
fn native_identity_is_visible_before_persistence_and_saved_only_after_turn_admission() {
    use nanika_extension_chat::session::{SessionEvent, SessionLocator};
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    _take_session_start(&mut process).unwrap();
    _send_active_event(
        &mut process,
        SessionEvent::Created(
            Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
                "cli-owned"
            )),
            std::env::temp_dir(),
            Vec::new()
        )
    );
    assert!(_take_state_request(&mut process).is_none());
    assert!(process.state().saved.is_none());
    _send_active_event(
        &mut process,
        SessionEvent::Message {
            session: "cli-owned".into(),
            message: nanika_extension_chat::ProviderMessage::new(
                "reply".into(),
                nanika_protocol::ConversationMessageRole::Assistant,
                "First streamed token".into()
            ),
            append: true
        }
    );
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(conversation.transcript.count, 1);
    _send_active_event(
        &mut process,
        SessionEvent::Resumable {
            locator: SessionLocator {
                session_id: "cli-owned".into(),
                directory: std::env::temp_dir()
            }
        }
    );
    let id = _state_request(&mut process);
    assert!(_send_enabled(&process));
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert_eq!(
        process.state().saved.as_ref().unwrap().session.session_id,
        "cli-owned"
    );
}

#[test]
fn denied_state_read_never_starts_native_creation_and_foreign_installation_is_not_restored() {
    use nanika_protocol::ExtensionStateResponse as Response;
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: Response::Failed {
            kind: nanika_protocol::ExtensionStateFailureKind::PermissionDenied
        }
    });
    assert!(_take_session_start(&mut process).is_none());
    assert!(_send_enabled(&process));

    let mut process = _codex_open();
    let id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "foreign-native".into();
    saved.data_root = saved.data_root.join("different-account-root");
    process.handle(Message::StateResponse {
        request_id: id,
        response: Response::Read {
            schema_version: 1,
            revision: 1,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    assert!(_take_session_start(&mut process).unwrap().2.is_none());
}

#[test]
fn modes_navigate_only_on_user_actions_and_commit_after_native_acknowledgement() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_extension_chat::{ProviderMode, ProviderModes, ProviderSessionSnapshot};
    use nanika_protocol::{ActionInvocation, ConversationEvent, NavigationEffect, ViewEvent};
    let mut process = _init_process(configuration::configuration());
    let conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    let binding = conversation.binding().to_owned();
    process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Running,
        None
    );
    _send_active_event(
        &mut process,
        SessionEvent::Created(
            Box::new(
                ProviderSessionSnapshot::new("native").modes(ProviderModes::new(
                    "workspace-write",
                    vec![
                        ProviderMode::new("workspace-write", "Workspace access"),
                        ProviderMode::new("read-only", "Read-only"),
                    ]
                ))
            ),
            std::env::temp_dir(),
            Vec::new()
        )
    );
    if let Some(session_id) = process
        .active_conversation()
        .and_then(|c| c.native_session())
        .map(str::to_owned)
    {
        let locator = nanika_extension_chat::session::SessionLocator {
            session_id,
            directory: std::env::temp_dir()
        };
        _send_active_event(
            &mut process,
            nanika_extension_chat::session::SessionEvent::Resumable { locator }
        );
    }

    let revision = process.active_conversation().unwrap().revision();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "modes".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    control_id: "composer".into(),
                    text: "/permissions".into()
                }
            }
        }
    )
    .unwrap();
    let Message::ViewUpdated {
        effect: NavigationEffect::Push { view_id, view, .. },
        view: Some(nanika_protocol::View::Conversation { .. }),
        ..
    } = response
    else {
        panic!()
    };
    assert_eq!(view_id, "modes");
    let nanika_protocol::View::List { list } = *view else {
        panic!()
    };
    let item = list.sections[0].items[1].id.clone();
    let revision = process.active_conversation().unwrap().revision();
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "select".into(),
                generation: 1,
                view_id: "modes".into(),
                revision,
                event: ViewEvent::ActionInvoked {
                    item_id: Some(item),
                    action_id: "select-mode".into(),
                    invocation: ActionInvocation::Explicit
                }
            }
        ),
        Some(Message::ViewUpdated {
            effect: NavigationEffect::Pop,
            view: None,
            ..
        })
    ));
    assert!(
        matches!(_take_session_command(&mut process), Some(nanika_extension_chat::session::SessionCommand::SetMode { mode }) if mode == "read-only")
    );
    assert!(_send_enabled(&process));
    _send_active_event(
        &mut process,
        SessionEvent::Configured {
            session: "native".into(),
            config: Vec::new(),
            metadata: Vec::new(),
            pending: true,
            modes: Some(ProviderModes::new(
                "read-only",
                vec![
                    ProviderMode::new("read-only", "Read-only"),
                    ProviderMode::new("workspace-write", "Workspace"),
                ]
            ))
        }
    );
    assert!(_send_enabled(&process));
    let revision = process.active_conversation().unwrap().revision();
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "refresh".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: ViewEvent::Invalidated
            }
        ),
        Some(Message::ViewUpdated {
            effect: NavigationEffect::None,
            view: Some(_),
            ..
        })
    ));
}

fn _ready_codex() -> ChatProcess {
    let mut process = _codex_open();
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_some());
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Created(
            Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
                "confirmed-native"
            )),
            std::env::temp_dir(),
            Vec::new()
        )
    );
    if let Some(session_id) = process
        .active_conversation()
        .and_then(|c| c.native_session())
        .map(str::to_owned)
    {
        let locator = nanika_extension_chat::session::SessionLocator {
            session_id,
            directory: std::env::temp_dir()
        };
        _send_active_event(
            &mut process,
            nanika_extension_chat::session::SessionEvent::Resumable { locator }
        );
    }

    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(_send_enabled(&process));
    let binding = process.active_conversation().unwrap().binding().to_owned();
    process
        .active_conversation_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::TextSubmitted {
            binding,
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "Previously completed user message".into()
        })
        .unwrap();
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_some());
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Finished {
            submission: 1,
            result: Ok(nanika_extension_chat::ProviderTurnOutcome::Completed)
        }
    );
    process.effects_mut().clear();
    assert!(_send_enabled(&process));
    process
}

fn _recover(process: &mut ChatProcess, submission: u32) -> Message {
    let conversation = process.active_conversation().unwrap();
    let revision = conversation.revision();
    let nanika_protocol::View::Conversation { conversation: view } = conversation.publication()
    else {
        panic!()
    };
    _handle(
        process,
        Message::ViewEvent {
            request_id: "recover".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: view.binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "recover".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    )
    .unwrap()
}

#[test]
fn explicit_provider_choice_is_saved_before_setup_and_next_invocation_skips_inventory() {
    let mut process = _codex_open_with_directory(None);
    let (binding, conv_revision) = {
        let conversation = process.active_conversation().unwrap();
        (conversation.binding().to_owned(), conversation.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conv_revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(_take_discovery(&mut process).is_some());
    let providers_revision = process.providers_revision();
    let open_codex = Message::ViewEvent {
        request_id: "explicit".into(),
        generation: 1,
        view_id: "provider-switch".into(),
        revision: providers_revision,
        event: nanika_protocol::ViewEvent::ActionInvoked {
            item_id: Some("codex".into()),
            action_id: "chat".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    assert!(matches!(
        _handle(&mut process, open_codex),
        Some(Message::ViewUpdated { .. })
    ));
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let Message::StateRequest {
        request_id,
        request: nanika_protocol::ExtensionStateRequest::Replace { value, .. }
    } = _take_state_request(&mut process).unwrap()
    else {
        panic!()
    };
    assert_eq!(value, serde_json::json!({"preferredProvider": "codex"}));
    assert!(_take_session_start(&mut process).is_none());
    process.handle(Message::StateResponse {
        request_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 1 }
    });
    assert!(process.state().saved.is_none());
    assert_eq!(
        process.state().preferred,
        Some(nanika_extension_chat::Provider::Codex)
    );
    _handle(
        &mut process,
        Message::ViewClose {
            request_id: "close".into(),
            view_id: "conversation".into()
        }
    );
    let Some(Message::Result {
        effect: nanika_protocol::NavigationEffect::Push { view_id, view, .. },
        ..
    }) = _handle(&mut process, _invoke())
    else {
        panic!()
    };
    assert_eq!(view_id, "conversation");
    view.validate().unwrap();
    assert!(_take_discovery(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
}

#[test]
fn remembered_provider_opens_before_discovery_and_probes_only_codex() {
    for found in [true, false] {
        let mut process = _init_process(configuration::configuration());
        assert!(_handle(&mut process, _invoke()).is_none());
        let id = _state_request(&mut process);
        process.handle(Message::StateResponse {
            request_id: id,
            response: nanika_protocol::ExtensionStateResponse::Read {
                schema_version: 1,
                revision: 1,
                value: serde_json::json!({"preferredProvider": "codex"})
            }
        });
        let Some(Message::Result {
            effect: nanika_protocol::NavigationEffect::Push { view_id, view, .. },
            ..
        }) = _take_reply(&mut process)
        else {
            panic!()
        };
        assert_eq!(view_id, "conversation");
        let nanika_protocol::View::Conversation { conversation } = *view else {
            panic!()
        };
        conversation.validate().unwrap();
        assert!(conversation.loading.is_some());
        let binding = conversation.binding;
        assert!(
            process
                .providers_list()
                .sections
                .iter()
                .all(|section| section.items.is_empty())
        );
        let requested = _take_discovery(&mut process).unwrap();
        assert_eq!(requested.providers.len(), 1);
        assert_eq!(
            requested.providers[0].provider,
            nanika_extension_chat::Provider::Codex
        );
        assert!(!process.has_background_work());
        process
            .active_conversation_mut()
            .unwrap()
            .event(nanika_protocol::ConversationEvent::TextSubmitted {
                binding: binding.clone(),
                control_id: "composer".into(),
                submission_id: 1.try_into().unwrap(),
                text: "First input during discovery".into()
            })
            .unwrap();
        process.flush_for_test();
        assert!(_take_session_command(&mut process).is_none());
        process.on_discovery_started(7);
        assert!(_take_reply(&mut process).is_none());
        process.on_discovered(
            7,
            Ok(if found {
                vec![nanika_extension_chat::ProviderInstallation {
                    provider: nanika_extension_chat::Provider::Codex,
                    detection: nanika_extension_chat::ProviderDetection::Detected {
                        version: "test".into()
                    },
                    configured_path: None,
                    executable: Some(_test_executable())
                }]
            } else {
                Vec::new()
            })
        );
        assert!(_take_reply(&mut process).is_none());
        let nanika_protocol::View::Conversation { conversation } =
            process.active_conversation().unwrap().publication()
        else {
            panic!()
        };
        assert_eq!(conversation.binding, binding);
        if found {
            assert_eq!(process.session_count(), 1);
            assert!(process.active_conversation().unwrap().needs_directory());
            assert!(conversation.setup.is_some());
            assert!(conversation.loading.is_none());
            assert!(_take_session_start(&mut process).is_none());
            assert_eq!(process.active_conversation().unwrap().commands.len(), 1);
            assert!(_take_session_command(&mut process).is_none());
            assert!(_take_state_request(&mut process).is_none());
            assert!(!matches!(
                process.active_session().unwrap().worker_state,
                SessionWorkerState::Retiring
            ));
            assert!(!_take_session_close(&mut process));
        } else {
            assert!(conversation.loading.is_none());
            assert!(!process.has_background_work());
            assert!(process.active_conversation().unwrap().commands.is_empty());
            process
                .active_conversation_mut()
                .unwrap()
                .event(nanika_protocol::ConversationEvent::TextSubmitted {
                    binding: binding.clone(),
                    control_id: "composer".into(),
                    submission_id: 2.try_into().unwrap(),
                    text: "Retry discovery on this input".into()
                })
                .unwrap();
            process.flush_for_test();
            assert!(_take_session_command(&mut process).is_none());
            assert!(_take_discovery(&mut process).is_some());
            assert_eq!(process.active_conversation().unwrap().commands.len(), 1);
            assert!(
                conversation
                    .actions
                    .iter()
                    .any(|action| action.id == "providers" && action.enabled)
            );
        }
    }
}

#[test]
fn entry_state_failure_completes_invocation_explicitly_and_can_be_retried() {
    let mut process = _init_process(configuration::configuration());
    assert!(_handle(&mut process, _invoke()).is_none());
    let id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Failed {
            kind: nanika_protocol::ExtensionStateFailureKind::Storage
        }
    });
    assert!(
        matches!(_take_reply(&mut process), Some(Message::Error { error, .. }) if error.code == "state_unavailable")
    );
    assert!(_take_reply(&mut process).is_none());
    assert!(_handle(&mut process, _invoke()).is_none());
    assert!(_take_state_request(&mut process).is_some());
}

#[test]
fn switching_inventory_pushes_then_pops_without_rebinding_and_stays_available_during_work() {
    let mut process = _ready_codex();
    let nanika_protocol::View::Conversation {
        conversation: before
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    let event = nanika_protocol::ViewEvent::Conversation {
        event: nanika_protocol::ConversationEvent::ActionInvoked {
            binding: before.binding.clone(),
            submission_id: 2.try_into().unwrap(),
            action_id: "providers".into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    };
    let switch_revision = process.active_conversation().unwrap().revision();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: switch_revision,
            event
        }
    )
    .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Push { ref view_id, .. },
            ..
        } if view_id == "provider-switch"
    ));
    let providers_revision = process.providers_revision();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "return".into(),
            generation: 1,
            view_id: "provider-switch".into(),
            revision: providers_revision,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    )
    .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Pop,
            ..
        }
    ));
    let nanika_protocol::View::Conversation {
        conversation: after
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert_eq!(before.binding, after.binding);
    assert_eq!(before.transcript, after.transcript);
    let active_binding = after.binding;
    process
        .active_conversation_mut()
        .unwrap()
        .event(nanika_protocol::ConversationEvent::TextSubmitted {
            binding: active_binding.clone(),
            control_id: "composer".into(),
            submission_id: 3.try_into().unwrap(),
            text: "accepted work".into()
        })
        .unwrap();
    process.flush_for_test();
    // The event loop dispatches accepted input before reading the next UI event.
    assert!(matches!(
        _take_session_command(&mut process),
        Some(nanika_extension_chat::session::SessionCommand::Prompt { .. })
    ));
    let nanika_protocol::View::Conversation {
        conversation: working
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert!(
        working
            .actions
            .iter()
            .find(|action| action.id == "providers")
            .unwrap()
            .enabled
    );
    assert!(
        process
            .active_conversation_mut()
            .unwrap()
            .event(nanika_protocol::ConversationEvent::ActionInvoked {
                binding: active_binding,
                submission_id: 4.try_into().unwrap(),
                action_id: "providers".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            })
            .is_ok()
    );
}

fn _invoke() -> Message {
    Message::Invoke {
        request_id: "entry".into(),
        generation: 1,
        entry_id: "chat".into(),
        action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
    }
}

fn _codex_open() -> ChatProcess {
    _codex_open_in(std::env::current_dir().unwrap())
}

fn _codex_open_in(directory: std::path::PathBuf) -> ChatProcess {
    _codex_open_with_directory(Some(directory))
}

fn _codex_open_with_directory(directory: Option<std::path::PathBuf>) -> ChatProcess {
    let mut values = configuration::configuration().into_values();
    values.insert(
        "chat.directory".into(),
        serde_json::json!(directory.into_iter().collect::<Vec<_>>())
    );
    let mut process = _init_process(nanika_protocol::ExtensionConfiguration::new(values));
    process.set_installations(vec![nanika_extension_chat::ProviderInstallation {
        provider: nanika_extension_chat::Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "test".into()
        },
        configured_path: None,
        executable: Some(_test_executable())
    }]);
    // Connection tests exercise native locator recovery independently of explicit provider choice.
    process
        .connect_provider_for_test(process.provider())
        .unwrap();
    process.active_conversation_mut().unwrap().reopen();
    process
}

fn _state_request(process: &mut ChatProcess) -> String {
    match _take_state_request(process).unwrap() {
        Message::StateRequest { request_id, .. } => request_id,
        _ => panic!()
    }
}

fn _send_enabled(process: &ChatProcess) -> bool {
    let view = process.active_conversation().unwrap().publication();
    view.validate().unwrap();
    let nanika_protocol::View::Conversation { conversation } = view else {
        panic!()
    };
    conversation
        .actions
        .iter()
        .find(|action| action.id == "send")
        .unwrap()
        .enabled
}

#[test]
fn first_inputs_wait_for_startup_and_failed_start_is_retried_only_by_new_input() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ConversationEvent, ExtensionStateResponse, View};
    let mut process = _codex_open_with_directory(Some(std::env::temp_dir()));
    for submission in 1..=2 {
        let conversation = process.active_conversation_mut().unwrap();
        let View::Conversation { conversation: view } = conversation.publication() else {
            panic!()
        };
        conversation
            .event(ConversationEvent::TextSubmitted {
                binding: view.binding,
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: format!("input {submission}")
            })
            .unwrap();
        process.flush_for_test();
        assert!(_take_session_command(&mut process).is_none());
    }
    assert_eq!(process.active_conversation().unwrap().commands.len(), 2);
    assert!(_take_session_start(&mut process).is_none());
    let request_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id,
        response: ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_some());
    assert!(
        matches!(_take_session_command(&mut process), Some(SessionCommand::Prompt { submission: 1, text }) if text.text() == "input 1")
    );
    assert!(
        matches!(_take_session_command(&mut process), Some(SessionCommand::Prompt { submission: 2, text }) if text.text() == "input 2")
    );
    assert!(_take_session_command(&mut process).is_none());
    _send_active_closed(&mut process, Some("native process spawn failed"));
    assert!(_take_session_command(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
    let conversation = process.active_conversation_mut().unwrap();
    let View::Conversation { conversation: view } = conversation.publication() else {
        panic!()
    };
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: view.binding,
            control_id: "composer".into(),
            submission_id: 3.try_into().unwrap(),
            text: "explicit retry".into()
        })
        .unwrap();
    process.flush_for_test();
    assert!(_take_session_start(&mut process).is_some());
    assert!(
        matches!(_take_session_command(&mut process), Some(SessionCommand::Prompt { submission: 3, text }) if text.text() == "explicit retry")
    );
    assert!(_take_session_command(&mut process).is_none());
}

#[test]
fn retained_failure_keeps_route_revision_and_navigation_usable() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ActionInvocation, ConversationEvent, View, ViewEvent};
    let mut process = _ready_codex();
    let session = process
        .active_conversation()
        .unwrap()
        .native_session()
        .unwrap()
        .to_owned();
    _send_active_closed(
        &mut process,
        Some("thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer")
    );
    process.park_active_for_test();
    let mut newer = ChatConversation::new(Provider::Codex, 99, ProviderCapabilities::full());
    newer.set_revision(1000);
    newer.commands.push_back(SessionCommand::Load {
        session,
        directory: std::env::temp_dir()
    });
    process.insert_test_session(Provider::Codex, newer, SessionWorkerState::Idle, None);
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    let previous = process.active_conversation().unwrap().revision();
    assert!(
        previous > 1000,
        "Retained sessions must advance the mounted route revision"
    );
    assert!(matches!(_handle(&mut process, Message::ViewEvent {
        request_id: "refresh".into(), generation: 1, view_id: "conversation".into(),
        revision: 1000, event: ViewEvent::Invalidated
    }), Some(Message::ViewUpdated { revision, .. }) if revision > previous));
    // A failed worker does not retire the UI. Exercise real protocol dispatch,
    // including child navigation and reopening the conversation after Esc.
    for action in ["history", "new", "providers"] {
        let state = process.active_conversation_mut().unwrap();
        state.close_child("history");
        state.open = false;
        state.reopen();
        let revision = state.revision();
        let View::Conversation { conversation } = state.publication() else {
            panic!()
        };
        assert!(
            matches!(
                _handle(
                    &mut process,
                    Message::ViewEvent {
                        request_id: action.into(),
                        generation: 1,
                        view_id: "conversation".into(),
                        revision,
                        event: ViewEvent::Conversation {
                            event: ConversationEvent::ActionInvoked {
                                binding: conversation.binding,
                                submission_id: 1.try_into().unwrap(),
                                action_id: action.into(),
                                invocation: ActionInvocation::Explicit
                            }
                        }
                    }
                ),
                Some(Message::ViewUpdated { .. })
            ),
            "Action {action} failed after a provider error"
        );
    }
}

#[test]
fn new_after_failure_acknowledges_the_replacement_conversation() {
    use nanika_protocol::{ActionInvocation, ConversationEvent, View, ViewEvent};
    let mut process = _ready_codex();
    _send_active_closed(&mut process, Some("native startup failed"));
    let state = process.active_conversation().unwrap();
    let revision = state.revision();
    let View::Conversation { conversation } = state.publication() else {
        panic!()
    };
    let old_binding = conversation.binding.clone();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "new".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: conversation.binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "new".into(),
                    invocation: ActionInvocation::Explicit
                }
            }
        }
    )
    .unwrap();
    assert!(_take_session_command(&mut process).is_none());
    let Message::ViewUpdated {
        view: Some(View::Conversation { conversation }),
        revision: next,
        ..
    } = response
    else {
        panic!()
    };
    assert!(next > revision);
    assert_ne!(conversation.binding, old_binding);
    assert!(conversation.transcript.count == 0);
    assert!(matches!(
        _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "history".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision: next,
                event: ViewEvent::Conversation {
                    event: ConversationEvent::ActionInvoked {
                        binding: conversation.binding,
                        submission_id: 1.try_into().unwrap(),
                        action_id: "history".into(),
                        invocation: ActionInvocation::Explicit
                    }
                }
            }
        ),
        Some(Message::ViewUpdated { .. })
    ));
}

#[test]
fn new_during_startup_preserves_accepted_input_in_its_original_owner() {
    use nanika_extension_chat::session::SessionCommand;
    use nanika_protocol::{ActionInvocation, ConversationEvent, ExtensionStateResponse, View};
    let mut process = _codex_open_in(std::env::temp_dir());
    let original_owner = process.active_owner().unwrap();
    let request_id = _state_request(&mut process);
    let conversation = process.active_conversation_mut().unwrap();
    let View::Conversation { conversation: view } = conversation.publication() else {
        panic!()
    };
    conversation
        .event(ConversationEvent::TextSubmitted {
            binding: view.binding.clone(),
            control_id: "composer".into(),
            submission_id: 1.try_into().unwrap(),
            text: "accepted before startup".into()
        })
        .unwrap();
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    process
        .active_conversation_mut()
        .unwrap()
        .event(ConversationEvent::ActionInvoked {
            binding: view.binding,
            submission_id: 2.try_into().unwrap(),
            action_id: "new".into(),
            invocation: ActionInvocation::Explicit
        })
        .unwrap();
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    assert_ne!(process.active_owner(), Some(original_owner));
    assert!(
        process
            .session(original_owner)
            .unwrap()
            .conversation
            .has_background_work()
    );
    assert!(_take_background_start(&mut process).is_none());
    process.handle(Message::StateResponse {
        request_id,
        response: ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    let (owner, _, _, _, _) = _take_background_start(&mut process).unwrap();
    assert_eq!(owner, original_owner);
    let (owner, command) = _take_background_command(&mut process).unwrap();
    assert_eq!(owner, original_owner);
    assert!(
        matches!(command, SessionCommand::Prompt { text, .. } if text.text() == "accepted before startup")
    );
    assert!(_take_background_command(&mut process).is_none());
    let View::Conversation {
        conversation: visible
    } = process.active_conversation().unwrap().publication()
    else {
        panic!()
    };
    assert!(visible.transcript.count == 0);
}

#[test]
fn reopening_a_retiring_connection_waits_for_its_terminal_event() {
    use nanika_extension_chat::session::SessionCommand;
    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();
    let locator = process
        .active_session()
        .unwrap()
        .selected
        .as_ref()
        .unwrap()
        .session
        .clone();
    process.park_active_for_test();
    assert!(matches!(
        process.session(owner).unwrap().worker_state,
        SessionWorkerState::Retiring
    ));
    let mut replacement = ChatConversation::new(Provider::Codex, 99, ProviderCapabilities::full());
    replacement.set_revision(1000);
    replacement.commands.push_back(SessionCommand::Load {
        session: locator.session_id.clone(),
        directory: locator.directory.clone()
    });
    process.insert_test_session(Provider::Codex, replacement, SessionWorkerState::Idle, None);
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    assert_eq!(process.active_owner(), Some(owner));
    assert!(_take_session_start(&mut process).is_none());
    process.on_session_closed(owner, None);
    assert_eq!(_take_session_start(&mut process).unwrap().2, Some(locator));
    assert!(!process.active_session().unwrap().is_restarting());
}

#[test]
fn opening_history_updates_the_locator_used_by_later_automatic_reconnects() {
    use nanika_extension_chat::session::SessionCommand;
    let mut process = _ready_codex();
    let directory = std::env::temp_dir();
    process
        .active_conversation_mut()
        .unwrap()
        .commands
        .push_back(SessionCommand::Load {
            session: "another-native-thread".into(),
            directory: directory.clone()
        });
    process.flush_for_test();
    assert!(_take_session_command(&mut process).is_none());
    let locator = process
        .active_session()
        .unwrap()
        .selected
        .as_ref()
        .unwrap()
        .session
        .clone();
    assert_eq!(locator.session_id, "another-native-thread");
    assert_eq!(locator.directory, directory);
    assert_eq!(_take_session_start(&mut process).unwrap().2, Some(locator));
}

#[test]
fn published_codex_slash_commands_satisfy_host_view_response_contract() {
    use nanika_protocol::{ConversationEvent, NavigationEffect, ViewEvent};
    let mut process = _ready_codex();
    let mut submission = process
        .active_conversation()
        .unwrap()
        .last_operation_submission()
        .map_or(0, |id| id.get());
    let mut send_slash = |process: &mut ChatProcess, text: &str| {
        submission += 1;
        let conversation = process.active_conversation().unwrap();
        let revision = conversation.revision();
        let event = ViewEvent::Conversation {
            event: ConversationEvent::TextSubmitted {
                binding: conversation.binding().to_owned(),
                control_id: "composer".into(),
                submission_id: submission.try_into().unwrap(),
                text: text.into()
            }
        };
        let response = _handle(
            process,
            Message::ViewEvent {
                request_id: format!("slash-{submission}"),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: event.clone()
            }
        )
        .unwrap();
        let _ = _take_session_command(process);
        let Message::ViewUpdated {
            revision: response_revision,
            effect,
            view,
            ..
        } = response
        else {
            panic!("expected ViewUpdated for {text}: {response:?}");
        };
        assert!(response_revision > revision, "{text} must advance revision");
        if let Some(view) = &view {
            view.validate().unwrap();
        }
        event.validate_response(view.as_ref()).unwrap();
        effect
    };

    let effect = send_slash(&mut process, "/permissions");
    assert!(matches!(effect, NavigationEffect::Push { ref view_id, .. } if view_id == "modes"));
    _handle(
        &mut process,
        Message::ViewClose {
            request_id: "close-modes".into(),
            view_id: "modes".into()
        }
    );

    let effect = send_slash(&mut process, "/resume");
    assert!(matches!(effect, NavigationEffect::Push { ref view_id, .. } if view_id == "history"));
    _handle(
        &mut process,
        Message::ViewClose {
            request_id: "close-history".into(),
            view_id: "history".into()
        }
    );

    let effect = send_slash(&mut process, "/rename New Title");
    assert!(matches!(effect, NavigationEffect::None));

    let effect = send_slash(&mut process, "/new");
    assert!(matches!(effect, NavigationEffect::None));
}

#[test]
fn unsupported_slash_commands_surface_explicit_provider_error_and_retry_actions_are_reachable() {
    use nanika_protocol::{ConversationEvent, ConversationOperationState, View, ViewEvent};
    let mut process = _ready_codex();
    let conversation = process.active_conversation().unwrap();
    let revision = conversation.revision();
    let submission = conversation
        .last_operation_submission()
        .map_or(0, |id| id.get())
        + 1;
    let event = ViewEvent::Conversation {
        event: ConversationEvent::TextSubmitted {
            binding: conversation.binding().to_owned(),
            control_id: "composer".into(),
            submission_id: submission.try_into().unwrap(),
            text: "/compact".into()
        }
    };
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "unsupported-slash".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: event.clone()
        }
    )
    .unwrap();
    let Message::ViewUpdated {
        revision: response_revision,
        view: Some(view),
        ..
    } = response
    else {
        panic!("unsupported slash command must not be swallowed into invalid_view_event");
    };
    assert!(response_revision > revision);
    event.validate_response(Some(&view)).unwrap();
    let View::Conversation { conversation: view } = view else {
        panic!();
    };
    assert!(matches!(
        view.operation.as_ref().map(|operation| &operation.state),
        Some(ConversationOperationState::Failed { .. })
    ));

    // State failure always publishes retry-state regardless of error wording.
    process
        .active_conversation_mut()
        .unwrap()
        .state_failed("Session selection changed concurrently.");
    let View::Conversation { conversation: view } = process
        .active_conversation()
        .unwrap()
        .publication_for("conversation")
    else {
        panic!();
    };
    assert!(view.actions.iter().any(|action| action.id == "retry-state"));

    // Configuration change in conversation view exposes recover and rescans when installations were cleared.
    let mut process = _ready_codex();
    let mut cfg2_values = configuration::configuration().into_values();
    cfg2_values.insert("chat.codex.executable".into(), "/custom/codex".into());
    let _ = _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-2".into(),
            configuration: nanika_protocol::ExtensionConfiguration::new(cfg2_values)
        }
    );
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    let View::Conversation { conversation: view } = process
        .active_conversation()
        .unwrap()
        .publication_for("conversation")
    else {
        panic!();
    };
    assert!(view.actions.iter().any(|action| action.id == "recover"));
    let revision = process.active_conversation().unwrap().revision();
    let next_sub = process
        .active_conversation()
        .unwrap()
        .last_operation_submission()
        .map_or(0, |id| id.get())
        + 1;
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "recover-config".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: view.binding,
                    submission_id: next_sub.try_into().unwrap(),
                    action_id: "recover".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(_take_discovery(&mut process).is_some());
}

#[test]
fn history_search_same_text_advances_revision_and_read_only_commands_drain_without_worker() {
    use nanika_protocol::ViewEvent;
    let mut process = _ready_codex();
    let (binding, revision, submission) = {
        let conversation = process.active_conversation().unwrap();
        (
            conversation.binding().to_owned(),
            conversation.revision(),
            conversation
                .last_operation_submission()
                .map_or(1, |id| id.get() + 1)
        )
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let _ = _take_history_request(&mut process);
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::History(Ok(Box::new(
            nanika_extension_chat::ProviderHistoryPage::new(Vec::new())
        )))
    );
    let revision = process.active_conversation().unwrap().revision();
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "same-query".into(),
            generation: 1,
            view_id: "history".into(),
            revision,
            event: ViewEvent::SearchChanged {
                text: String::new(),
                minimum_items: 1.try_into().unwrap()
            }
        }
    )
    .unwrap();
    assert!(matches!(
        response,
        Message::ViewUpdated {
            revision: response_revision,
            view: Some(_),
            ..
        } if response_revision > revision
    ));
    let history_revision = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "new-query".into(),
            generation: 1,
            view_id: "history".into(),
            revision: history_revision,
            event: ViewEvent::SearchChanged {
                text: "alpha".into(),
                minimum_items: 1.try_into().unwrap()
            }
        }
    );
    assert!(_take_history_request(&mut process).is_some());
}

#[test]
fn history_selection_and_default_directory_promote_conversation_over_onboarding_routes() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_protocol::{ConversationEvent, NavigationEffect, View, ViewEvent};
    for onboarding in [false, true] {
        let mut process = _ready_codex();
        if onboarding {
            process.open_providers_root();
            process
                .active_conversation_mut()
                .unwrap()
                .choose_directory();
        }
        let (revision, binding, submission) = {
            let conversation = process.active_conversation().unwrap();
            (
                conversation.revision(),
                conversation.binding().to_owned(),
                conversation.last_operation_submission().unwrap().get() + 1
            )
        };
        let response = _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "open-history".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: ViewEvent::Conversation {
                    event: ConversationEvent::ActionInvoked {
                        binding,
                        submission_id: submission.try_into().unwrap(),
                        action_id: "history".into(),
                        invocation: nanika_protocol::ActionInvocation::Explicit
                    }
                }
            }
        )
        .unwrap();
        assert!(
            matches!(response, Message::ViewUpdated { effect: NavigationEffect::Push { ref view_id, .. }, .. } if view_id == "history")
        );
        let _ = _take_history_request(&mut process);
        _send_active_event(
            &mut process,
            SessionEvent::History(Ok(Box::new(serde_json::from_value(serde_json::json!({
                "sessions": [{"sessionId": "from-history", "cwd": std::env::temp_dir(), "title": "Chosen history"}]
            })).unwrap())))
        );
        let (history_rev, item_id) = {
            let conversation = process.active_conversation().unwrap();
            let View::List { list } = conversation.publication_for("history") else {
                panic!()
            };
            (
                conversation.revision(),
                list.sections[0].items[0].id.clone()
            )
        };
        let response = _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "choose-history".into(),
                generation: 1,
                view_id: "history".into(),
                revision: history_rev,
                event: ViewEvent::ActionInvoked {
                    item_id: Some(item_id),
                    action_id: "load".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        )
        .unwrap();
        assert!(
            matches!(response, Message::ViewUpdated { effect: NavigationEffect::Promote { ref view_id }, .. } if view_id == "conversation")
        );
        let _ = _take_session_start(&mut process);
        let conversation = process.active_conversation().unwrap();
        let View::Conversation { conversation: view } =
            conversation.publication_for("conversation")
        else {
            panic!()
        };
        assert!(view.setup.is_none());
        assert!(conversation.child_view().is_none());
        if onboarding {
            _handle(
                &mut process,
                Message::ViewClose {
                    request_id: "close-providers".into(),
                    view_id: "providers".into()
                }
            );
            assert!(!process.providers_root_open());
        }
        _handle(
            &mut process,
            Message::ViewClose {
                request_id: "leave-conversation".into(),
                view_id: "conversation".into()
            }
        );
        assert!(!process.active_conversation().unwrap().open);
    }

    let mut process = _ready_codex();
    process.open_providers_root();
    process
        .active_conversation_mut()
        .unwrap()
        .choose_directory();
    let (revision, binding, submission) = {
        let conversation = process.active_conversation().unwrap();
        (
            conversation.revision(),
            conversation.binding().to_owned(),
            conversation.last_operation_submission().unwrap().get() + 1
        )
    };
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "use-default-directory".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "use-default-directory".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    )
    .unwrap();
    assert!(
        matches!(response, Message::ViewUpdated { effect: NavigationEffect::Promote { ref view_id }, .. } if view_id == "conversation")
    );
}

fn _transcript_messages(process: &ChatProcess) -> Vec<nanika_protocol::ConversationMessage> {
    let conversation = process.active_conversation().unwrap();
    let source = conversation.transcript_source();
    let request = nanika_protocol::SourceRead::Transcript(nanika_protocol::TranscriptRead::Index {
        source,
        offset: 0,
        since: 0
    });
    let nanika_protocol::SourceChunk::Transcript { entries, .. } =
        conversation.read_source(&request).unwrap()
    else {
        panic!()
    };
    entries.into_iter().map(|entry| entry.message).collect()
}

#[test]
fn filtered_entry_discovery_preserves_dirty_providers_flag() {
    use nanika_protocol::{ConversationEvent, ViewEvent};

    let mut process = _init_process(configuration::configuration());
    let mut dirty_values = configuration::configuration().into_values();
    dirty_values.insert("chat.codex.executable".into(), "/custom/codex".into());
    process.handle(Message::ConfigurationChanged {
        request_id: "dirty".into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(dirty_values)
    });
    process.handle(Message::Invoke {
        request_id: "open".into(),
        generation: 1,
        entry_id: "chat".into(),
        action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
    });
    let state_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({"preferredProvider": "codex"})
        }
    });
    let discovery = _take_discovery(&mut process).unwrap();
    assert_eq!(discovery.providers.len(), 1);
    process.on_discovery_started(77);
    process.on_discovered(
        77,
        Ok(vec![nanika_extension_chat::ProviderInstallation {
            provider: Provider::Codex,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "test".into()
            },
            configured_path: None,
            executable: Some(_test_executable())
        }])
    );
    assert!(
        process._catalog.is_dirty(),
        "filtered entry scan must keep _providers_dirty true for full switch-agent scan"
    );

    let (binding, revision) = {
        let conversation = process.active_conversation().unwrap();
        (conversation.binding().to_owned(), conversation.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let full_discovery = _take_discovery(&mut process).unwrap();
    assert!(full_discovery.providers.len() > 1);
    process.on_discovery_started(78);
    process.on_discovered(78, Ok(Vec::new()));
    assert!(!process._catalog.is_dirty());
}

#[test]
fn cross_provider_switch_isolates_conversations_and_does_not_transfer_history() {
    use nanika_protocol::{ConversationEvent, ConversationMessageRole, ViewEvent};

    let mut process = _init_process(configuration::configuration());
    process.set_installations(vec![nanika_extension_chat::ProviderInstallation {
        provider: Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "test".into()
        },
        configured_path: None,
        executable: Some(_test_executable())
    }]);
    let mut claude_conv =
        ChatConversation::new(Provider::Claude, 1, ProviderCapabilities::minimal());
    claude_conv.receive(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "claude-native"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    claude_conv.receive(nanika_extension_chat::session::SessionEvent::Message {
        session: "claude-native".into(),
        message: nanika_extension_chat::ProviderMessage::new(
            "claude-msg-1".into(),
            ConversationMessageRole::User,
            "Claude message".into()
        ),
        append: false
    });
    claude_conv.receive(nanika_extension_chat::session::SessionEvent::History(Ok(
        Box::new(
            serde_json::from_value(serde_json::json!({
                "sessions": [{
                    "sessionId": "claude-old",
                    "cwd": "/tmp",
                    "title": "Claude History"
                }]
            }))
            .unwrap()
        )
    )));
    claude_conv.set_revision(15);
    let claude_owner = process.insert_test_session(
        Provider::Claude,
        claude_conv,
        SessionWorkerState::Idle,
        None
    );

    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let providers_revision = process.providers_revision();
    let reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "switch".into(),
            generation: 1,
            view_id: "provider-switch".into(),
            revision: providers_revision,
            event: ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    )
    .unwrap();
    assert!(matches!(reply, Message::ViewUpdated { .. }));

    let codex_owner = process.active_owner().unwrap();
    assert_ne!(codex_owner, claude_owner);
    assert_eq!(process.active_session().unwrap().provider, Provider::Codex);
    assert!(process.active_conversation().unwrap().revision() > 15);
    assert_eq!(
        process
            .active_conversation()
            .unwrap()
            .transcript_source()
            .count,
        0
    );
    assert_eq!(
        _history_list(process.active_conversation().unwrap()).sections[0].total,
        0
    );
    assert!(
        process
            .active_conversation()
            .unwrap()
            .child_view()
            .is_none()
    );
    assert!(_take_history_close(&mut process));
    assert!(_take_history_transfer(&mut process).is_none());
    assert_eq!(
        process.session(claude_owner).unwrap().provider,
        Provider::Claude
    );
    assert_eq!(
        _history_list(&process.session(claude_owner).unwrap().conversation).sections[0].total,
        1
    );
    assert_eq!(
        process
            .session(claude_owner)
            .unwrap()
            .conversation
            .transcript_source()
            .count,
        1
    );
}

#[test]
fn parked_session_start_resolves_its_own_provider_executable() {
    let mut process = _init_process(configuration::configuration());
    process.set_installations(vec![nanika_extension_chat::ProviderInstallation {
        provider: Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "test".into()
        },
        configured_path: None,
        executable: Some(_test_executable())
    }]);
    let mut claude_conv =
        ChatConversation::new(Provider::Claude, 1, ProviderCapabilities::minimal());
    claude_conv.context_mut().directory = Some(std::env::temp_dir());
    let parked_owner = process.insert_test_session(
        Provider::Claude,
        claude_conv,
        SessionWorkerState::PendingStart {
            initial: None,
            restore_saved: false
        },
        None
    );
    let mut codex_conv = ChatConversation::new(Provider::Codex, 2, ProviderCapabilities::full());
    codex_conv.context_mut().directory = Some(std::env::temp_dir());
    process.insert_test_session(
        Provider::Codex,
        codex_conv,
        SessionWorkerState::Running,
        None
    );
    process.flush_for_test();

    assert!(!process.effects().iter().any(
        |effect| matches!(effect, ChatEffect::StartSession { owner, .. } if *owner == parked_owner)
    ));
    assert!(!process.is_session_running(parked_owner));
}

#[test]
fn history_runtime_routes_requests_and_failures_without_u64_max_sentinel() {
    use nanika_extension_chat::session::SessionCommand;

    let mut process = _ready_codex();
    let owner_one = process.active_owner().unwrap();
    let owner_two = owner_one + 100;

    let pending_owner = process.insert_test_session(
        Provider::Claude,
        ChatConversation::new(Provider::Claude, 9, ProviderCapabilities::minimal()),
        SessionWorkerState::Idle,
        None
    );
    let (send, _recv) = nanika_extension_sdk::event_channel(8);
    let mut history = crate::history_runtime::HistoryRuntime::default();
    history.enqueue(
        pending_owner,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    process._catalog.begin_scan();
    // Pending discovery keeps history requests queued without emitting a missing-executable error.
    history.dispatch_pending(&send, &mut process);
    assert!(
        !_history_list(&process.session(pending_owner).unwrap().conversation).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
    );
    assert_eq!(history.requests.peek_next_owner(), Some(pending_owner));

    // Verify transfer_owner moves queued work to the new owner cleanly.
    if let Some(session) = process.session(owner_one) {
        assert_eq!(session.provider, Provider::Codex);
    }
    let mut history_retry = crate::history_runtime::HistoryRuntime::default();
    history_retry.enqueue(
        owner_one,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    history_retry.transfer_owner(owner_one, owner_two);
    history_retry.transfer_owner(owner_two, owner_one);
    if let Some(target) = process.history_target_for(owner_one) {
        assert_eq!(target.0, Provider::Codex);
    }
    history_retry.dispatch_pending(&send, &mut process);
    // Clear executable so discovery_pending=false + no executable fails immediately to the owner.
    let mut no_exec = _init_process(configuration::configuration());
    let no_exec_conv = ChatConversation::new(Provider::Claude, 1, ProviderCapabilities::minimal());
    let no_exec_owner = no_exec.insert_test_session(
        Provider::Claude,
        no_exec_conv,
        SessionWorkerState::Idle,
        None
    );
    let mut failing_history = crate::history_runtime::HistoryRuntime::default();
    failing_history.enqueue(
        no_exec_owner,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    failing_history.dispatch_pending(&send, &mut no_exec);
    assert!(
        _history_list(no_exec.active_conversation().unwrap()).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
    );
}

#[test]
fn history_runtime_handles_closed_and_discards_removed_owners() {
    use nanika_extension_chat::session::SessionCommand;

    let mut process = _init_process(configuration::configuration());
    let conv = ChatConversation::new(Provider::Claude, 1, ProviderCapabilities::minimal());
    let valid_owner =
        process.insert_test_session(Provider::Claude, conv, SessionWorkerState::Idle, None);
    let missing_owner = valid_owner + 500;
    let (send, _recv) = nanika_extension_sdk::event_channel(8);
    let mut history = crate::history_runtime::HistoryRuntime::default();

    history.enqueue(
        missing_owner,
        SessionCommand::History {
            query: "stale".into(),
            cursor: None
        }
    );
    history.enqueue(
        valid_owner,
        SessionCommand::History {
            query: "active".into(),
            cursor: None
        }
    );
    history.handle_closed(None, &mut process);
    history.dispatch_pending(&send, &mut process);

    assert!(history.requests.peek_next_owner().is_none());
    assert!(
        _history_list(&process.session(valid_owner).unwrap().conversation).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
    );
}

#[test]
fn parking_connected_empty_draft_prunes_session_after_worker_closes() {
    use nanika_protocol::ConversationEvent;

    let mut process = _codex_open_with_directory(Some(std::env::temp_dir()));
    let state_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_some());
    let draft_owner = process.active_owner().unwrap();
    let binding = process.active_conversation().unwrap().binding().to_owned();
    let revision = process.active_conversation().unwrap().revision();

    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "new".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "new".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(process.session(draft_owner).is_some());
    process.on_session_closed(draft_owner, None);
    assert!(process.session(draft_owner).is_none());
}

#[test]
fn saved_selection_flag_resets_after_save_so_later_reconnect_restores_saved_session() {
    use nanika_protocol::ConversationEvent;

    let mut process = _ready_codex();
    let binding = process.active_conversation().unwrap().binding().to_owned();
    let revision = process.active_conversation().unwrap().revision();

    // 1. Trigger explicit /new which sets _ignore_saved_selection = true and queues clear_selection.
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "new".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "new".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let clear_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: clear_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 2 }
    });

    // 2. Start & settle a new session as Resumable -> saves new locator and resets flag.
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "new-confirmed-session".into();
    saved.session.directory = std::env::temp_dir();
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Created(
            Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
                "new-confirmed-session"
            )),
            saved.session.directory.clone(),
            Vec::new()
        )
    );
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Resumable {
            locator: saved.session.clone()
        }
    );
    let save_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: save_id,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 3 }
    });

    // 3. Reconnect via recover after worker closes; must restore the saved session.
    let owner = process.active_owner().unwrap();
    let _ = process
        .active_session()
        .unwrap()
        .executable
        .clone()
        .unwrap();
    process.on_session_closed(owner, None);
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    let _ = _recover(&mut process, 1);

    assert_eq!(
        _take_session_start(&mut process).unwrap().2,
        Some(saved.session)
    );
}

#[test]
fn reopening_active_provider_with_missing_executable_triggers_connect() {
    let mut values = configuration::configuration().into_values();
    values.insert(
        "chat.directory".into(),
        serde_json::json!([std::env::temp_dir()])
    );
    let mut process = _init_process(nanika_protocol::ExtensionConfiguration::new(values));
    let mut codex_conv = ChatConversation::new(Provider::Codex, 1, ProviderCapabilities::full());
    codex_conv.disconnected("discovery failed");
    process.insert_test_session(Provider::Codex, codex_conv, SessionWorkerState::Idle, None);
    let exec = _test_executable();
    let detected = nanika_extension_chat::ProviderInstallation {
        provider: Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "test".into()
        },
        configured_path: None,
        executable: Some(exec)
    };
    process.set_installations(vec![detected]);
    let (binding, conv_revision) = {
        let conversation = process.active_conversation().unwrap();
        (conversation.binding().to_owned(), conversation.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conv_revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );

    let providers_revision = process.providers_revision();
    let reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open".into(),
            generation: 1,
            view_id: "provider-switch".into(),
            revision: providers_revision,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    )
    .unwrap();
    assert!(matches!(reply, Message::ViewUpdated { .. }));
    assert!(process.active_session().unwrap().executable.is_some());
    let state_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_some());
}

#[test]
fn switching_provider_while_state_save_is_pending_persists_selection_after_saved() {
    let mut process = _codex_open_with_directory(None);
    let state_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 1,
            value: serde_json::json!({})
        }
    });
    assert!(process.state().loaded());

    let exec = _test_executable();
    process.set_installations(vec![nanika_extension_chat::ProviderInstallation {
        provider: Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "1.0.0".into()
        },
        configured_path: None,
        executable: Some(exec)
    }]);

    let conv_revision = process.active_conversation().unwrap().revision();
    let binding = process.active_conversation().unwrap().binding().to_owned();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-switch".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conv_revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );

    let p_rev = process.providers_revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "pick-1".into(),
            generation: 1,
            view_id: "provider-switch".into(),
            revision: p_rev,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    );
    let replace_1 = _state_request(&mut process);
    assert!(process.state().pending());

    let conv_rev2 = process.active_conversation().unwrap().revision();
    let binding2 = process.active_conversation().unwrap().binding().to_owned();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-switch-2".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: conv_rev2,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: binding2,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "providers".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let p_rev2 = process.providers_revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "pick-2".into(),
            generation: 1,
            view_id: "provider-switch".into(),
            revision: p_rev2,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    );
    process.handle(Message::StateResponse {
        request_id: replace_1,
        response: nanika_protocol::ExtensionStateResponse::Replaced { revision: 2 }
    });
    assert!(matches!(
        _take_state_request(&mut process),
        Some(Message::StateRequest {
            request: nanika_protocol::ExtensionStateRequest::Replace {
                expected_revision: 2,
                ..
            },
            ..
        })
    ));
}

#[test]
fn emit_running_commands_queues_active_commands_while_entry_connecting_after_config_change() {
    use nanika_protocol::ConversationEvent;

    let mut process = _ready_codex();
    while _take_session_command(&mut process).is_some() {}

    let mut values = configuration::configuration().into_values();
    values.insert("chat.codex.executable".into(), "/custom/codex".into());
    process.handle(Message::ConfigurationChanged {
        request_id: "change-exec".into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(values)
    });
    assert!(
        process
            .active_session()
            .unwrap()
            .conversation
            .connection_changed
    );

    // Reconnecting via "recover" starts discovery and sets `_entry_connecting = true` while worker stays Running.
    let binding = process.active_conversation().unwrap().binding().to_owned();
    let revision = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "recover".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: binding.clone(),
                    submission_id: 2.try_into().unwrap(),
                    action_id: "recover".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let revision = process.active_conversation().unwrap().revision();

    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "send-during-reconnect".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    submission_id: 3.try_into().unwrap(),
                    control_id: "composer".into(),
                    text: "Wait for reconnect".into()
                }
            }
        }
    );
    // Must stay queued without emitting SendCommand to the stale running worker.
    assert!(_take_session_command(&mut process).is_none());
    assert!(
        !process
            .active_session()
            .unwrap()
            .conversation
            .commands
            .is_empty()
    );
}

#[test]
fn history_runtime_fails_queued_request_when_stale_worker_is_alive_and_target_lacks_executable() {
    use nanika_extension_chat::session::SessionCommand;

    let mut process = _ready_codex();
    let codex_owner = process.active_owner().unwrap();
    let (send, _recv) = nanika_extension_sdk::event_channel(8);
    let mut history = crate::history_runtime::HistoryRuntime::default();

    // Start a live worker for Codex.
    history.enqueue(
        codex_owner,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    history.dispatch_pending(&send, &mut process);
    history.requests.active.take();

    // Insert a Claude session without an executable while discovery is idle, then enqueue history.
    let claude_conv = ChatConversation::new(Provider::Claude, 9, ProviderCapabilities::minimal());
    let claude_owner = process.insert_test_session(
        Provider::Claude,
        claude_conv,
        SessionWorkerState::Idle,
        None
    );
    history.enqueue(
        claude_owner,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    history.dispatch_pending(&send, &mut process);

    assert!(history.requests.peek_next_owner().is_none());
    assert!(
        _history_list(&process.session(claude_owner).unwrap().conversation).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
    );
}

#[test]
fn global_proxy_updates_agents_without_override_and_leaves_explicit_overrides_intact() {
    use nanika_extension_chat::ChatConfig;
    use nanika_protocol::ExtensionConfiguration;

    let mut values = configuration::configuration().into_values();
    values.insert("chat.codex.proxy".into(), "socks5://127.0.0.1:1080".into());
    let initial = ExtensionConfiguration::new(values.clone());
    let codex_settings =
        ChatConfig::from_configuration(&initial).resolved_provider_settings(Provider::Codex);
    let claude_settings =
        ChatConfig::from_configuration(&initial).resolved_provider_settings(Provider::Claude);

    let mut codex_process = _init_process(initial.clone());
    let codex_owner = codex_process.insert_test_session(
        Provider::Codex,
        ChatConversation::new(Provider::Codex, 1, ProviderCapabilities::full()),
        SessionWorkerState::Running,
        codex_settings
    );
    values.insert("chat.proxy".into(), "http://127.0.0.1:8888".into());
    _handle(
        &mut codex_process,
        Message::ConfigurationChanged {
            request_id: "cfg-codex-proxy".into(),
            configuration: ExtensionConfiguration::new(values.clone())
        }
    );
    assert!(
        !codex_process
            .session(codex_owner)
            .unwrap()
            .conversation
            .connection_changed
    );

    let mut claude_process = _init_process(initial);
    let claude_owner = claude_process.insert_test_session(
        Provider::Claude,
        ChatConversation::new(Provider::Claude, 2, ProviderCapabilities::full()),
        SessionWorkerState::Running,
        claude_settings
    );
    _handle(
        &mut claude_process,
        Message::ConfigurationChanged {
            request_id: "cfg-claude-proxy".into(),
            configuration: ExtensionConfiguration::new(values)
        }
    );
    assert!(
        claude_process
            .session(claude_owner)
            .unwrap()
            .conversation
            .connection_changed
    );
}

#[test]
fn config_change_updates_parked_sessions_and_allows_loading_history_or_recovering_parked_sessions()
{
    use nanika_extension_chat::ChatConfig;
    use nanika_extension_chat::session::SessionLocator;
    use nanika_protocol::ExtensionConfiguration;

    let mut process = _ready_codex();
    let old_owner = process.active_owner().unwrap();
    let parked_dir = std::env::temp_dir();

    // Park a Running Codex session and a Retiring Codex session, keeping a separate active session.
    let mut running_parked =
        ChatConversation::new(Provider::Codex, 5, ProviderCapabilities::full());
    running_parked.receive(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "parked-running"
        )),
        parked_dir.clone(),
        Vec::new()
    ));
    let running_owner = process.insert_test_session(
        Provider::Codex,
        running_parked,
        SessionWorkerState::Running,
        process
            .active_session()
            .unwrap()
            .connection_settings
            .clone()
    );

    let mut retiring_parked =
        ChatConversation::new(Provider::Codex, 6, ProviderCapabilities::full());
    retiring_parked.receive(nanika_extension_chat::session::SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "parked-retiring"
        )),
        parked_dir.clone(),
        Vec::new()
    ));
    let retiring_owner = process.insert_test_session(
        Provider::Codex,
        retiring_parked,
        SessionWorkerState::Retiring,
        process
            .active_session()
            .unwrap()
            .connection_settings
            .clone()
    );
    let mut retiring_selected = process
        .session(old_owner)
        .unwrap()
        .selected
        .clone()
        .unwrap();
    retiring_selected.executable = std::path::PathBuf::from("/old/codex");
    retiring_selected.session = SessionLocator {
        session_id: "parked-retiring".into(),
        directory: parked_dir.clone()
    };
    process._sessions.get_mut(retiring_owner).unwrap().selected = Some(retiring_selected);
    process.activate_session_for_test(old_owner);

    // Change global proxy so all Codex sessions become stale.
    let mut values = configuration::configuration().into_values();
    values.insert("chat.proxy".into(), "http://127.0.0.1:7890".into());
    let updated_cfg = ExtensionConfiguration::new(values);
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy".into(),
            configuration: updated_cfg.clone()
        }
    );
    assert!(process.session(old_owner).unwrap().is_restarting());
    assert!(_take_session_close(&mut process));
    assert!(
        process
            .session(running_owner)
            .unwrap()
            .conversation
            .connection_changed
    );

    // Pure proxy changes preserve resolved installations without re-running background discovery.
    assert!(_take_discovery(&mut process).is_none());
    let exe = _test_executable();

    // 1. Open an unparked history session via SessionCommand::Load -> must immediately emit StartSession.
    let (open_rev, open_binding) = {
        let conv = process.active_conversation().unwrap();
        (conv.revision(), conv.binding().to_owned())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "hist-open".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision: open_rev,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: open_binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let _ = _take_history_request(&mut process);
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::History(Ok(Box::new(
            nanika_extension_chat::ProviderHistoryPage::new(vec![
                nanika_extension_chat::ProviderHistoryEntry {
                    session_id: "unparked-hist-1".into(),
                    cwd: parked_dir.clone(),
                    title: Some("History One".into())
                },
            ])
        )))
    );
    let (hist_rev, item_id) = {
        let conv = process.active_conversation().unwrap();
        let nanika_protocol::View::List { list } = conv.publication_for("history") else {
            panic!()
        };
        (conv.revision(), list.sections[0].items[0].id.clone())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "load-unparked".into(),
            generation: 2,
            view_id: "history".into(),
            revision: hist_rev,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some(item_id),
                action_id: "load".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    );
    let (started_exe, _, started_initial) = _take_session_start(&mut process).unwrap();
    assert_eq!(started_exe.candidate.launch_path, exe.candidate.launch_path);
    assert_eq!(
        started_initial,
        Some(SessionLocator {
            session_id: "unparked-hist-1".into(),
            directory: parked_dir.clone()
        })
    );
    assert!(!process.active_conversation().unwrap().connection_changed);
    assert_eq!(
        process.active_session().unwrap().connection_settings,
        ChatConfig::from_configuration(&updated_cfg).resolved_provider_settings(Provider::Codex)
    );

    // 2. Switching via Load to the parked Retiring session after config change must recover via _admitted_executable.
    let (open_rev2, open_binding2) = {
        let conv = process.active_conversation().unwrap();
        (conv.revision(), conv.binding().to_owned())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "hist-open-2".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision: open_rev2,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: open_binding2,
                    submission_id: 3.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let _ = _take_history_request(&mut process);
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::History(Ok(Box::new(
            nanika_extension_chat::ProviderHistoryPage::new(vec![
                nanika_extension_chat::ProviderHistoryEntry {
                    session_id: "parked-retiring".into(),
                    cwd: parked_dir,
                    title: Some("Retiring One".into())
                },
            ])
        )))
    );
    let (hist_rev2, item_id2) = {
        let conv = process.active_conversation().unwrap();
        let nanika_protocol::View::List { list } = conv.publication_for("history") else {
            panic!()
        };
        (conv.revision(), list.sections[0].items[0].id.clone())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "load-retiring".into(),
            generation: 2,
            view_id: "history".into(),
            revision: hist_rev2,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some(item_id2),
                action_id: "load".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    );
    assert_eq!(process.active_owner(), Some(retiring_owner));
    assert!(!process.active_conversation().unwrap().connection_changed);
    assert_eq!(
        process
            .active_session()
            .unwrap()
            .selected
            .as_ref()
            .unwrap()
            .executable,
        exe.candidate.canonical_path
    );
}

#[test]
fn created_ephemeral_id_and_revoked_restarting_executable_are_never_resumed_after_config_change() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_protocol::ExtensionConfiguration;

    // 1. Created (unpersisted) followed by config change + recover must NOT resume ephemeral ID.
    let mut process = _codex_open();
    let read_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: read_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    _take_session_start(&mut process).unwrap();
    _send_active_event(
        &mut process,
        SessionEvent::Created(
            Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
                "ephemeral-unpersisted"
            )),
            std::env::temp_dir(),
            Vec::new()
        )
    );
    assert!(
        process
            .active_session()
            .unwrap()
            .selected
            .as_ref()
            .unwrap()
            .session
            .session_id
            .is_empty()
    );
    let mut values = configuration::configuration().into_values();
    values.insert("chat.proxy".into(), "http://127.0.0.1:7891".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-change".into(),
            configuration: ExtensionConfiguration::new(values)
        }
    );
    assert!(_take_discovery(&mut process).is_none());
    let exe = _test_executable();
    assert!(_take_session_close(&mut process));
    let owner = process.active_owner().unwrap();
    process.on_session_closed(owner, None);
    let (_, _, initial) = _take_session_start(&mut process).unwrap();
    assert_eq!(initial, None);

    // 2. Configuration change revokes a Restarting session's executable so on_session_closed stays Idle.
    let mut restarting = ChatConversation::new(Provider::Codex, 8, ProviderCapabilities::full());
    restarting.receive(SessionEvent::Created(
        Box::new(nanika_extension_chat::ProviderSessionSnapshot::new(
            "parked-restarting-id"
        )),
        std::env::temp_dir(),
        Vec::new()
    ));
    let parked_settings = process.session(owner).unwrap().connection_settings.clone();
    let parked_restarting = process.insert_test_session(
        Provider::Codex,
        restarting,
        SessionWorkerState::Restarting { initial: None },
        parked_settings
    );
    process
        ._sessions
        .get_mut(parked_restarting)
        .unwrap()
        .executable = Some(exe.clone());
    process.activate_session_for_test(owner);
    let mut disabled_values = configuration::configuration().into_values();
    disabled_values.insert("chat.codex.enabled".into(), serde_json::json!(false));
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-disable-codex".into(),
            configuration: ExtensionConfiguration::new(disabled_values)
        }
    );
    assert!(
        process
            .session(parked_restarting)
            .unwrap()
            .executable
            .is_none()
    );
    process.on_session_closed(parked_restarting, None);
    assert!(matches!(
        process.session(parked_restarting).unwrap().worker_state,
        SessionWorkerState::Idle
    ));
    assert!(!process.effects().iter().any(|effect| matches!(
        effect,
        ChatEffect::StartSession { owner, .. } if *owner == parked_restarting
    )));

    // 3. Parked PendingStart clears connection_changed when started by _emit_session_starts.
    let mut pending_conv = ChatConversation::new(Provider::Codex, 9, ProviderCapabilities::full());
    pending_conv.connection_changed = true;
    pending_conv.context_mut().directory = Some(std::env::temp_dir());
    let parked_pending = process.insert_test_session(
        Provider::Codex,
        pending_conv,
        SessionWorkerState::PendingStart {
            initial: None,
            restore_saved: false
        },
        None
    );
    process
        ._sessions
        .get_mut(parked_pending)
        .unwrap()
        .executable = Some(exe);
    process.activate_session_for_test(owner);
    process.flush_for_test();
    assert!(
        !process
            .session(parked_pending)
            .unwrap()
            .conversation
            .connection_changed
    );

    // 4. Reverting proxy on a needs_directory session still allows directory onboarding to start.
    let mut dir_process = _codex_open_with_directory(None);
    let read_id2 = _state_request(&mut dir_process);
    dir_process.handle(Message::StateResponse {
        request_id: read_id2,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(dir_process.active_conversation().unwrap().needs_directory());
    let mut alt_cfg = configuration::configuration().into_values();
    alt_cfg.insert("chat.proxy".into(), "http://127.0.0.1:7892".into());
    _handle(
        &mut dir_process,
        Message::ConfigurationChanged {
            request_id: "cfg-dir-proxy".into(),
            configuration: ExtensionConfiguration::new(alt_cfg)
        }
    );
    _handle(
        &mut dir_process,
        Message::ConfigurationChanged {
            request_id: "cfg-dir-revert".into(),
            configuration: configuration::configuration()
        }
    );
    let _ = _take_discovery(&mut dir_process);
    dir_process.on_discovery_started(2);
    dir_process.on_discovered(
        2,
        Ok(vec![nanika_extension_chat::ProviderInstallation {
            provider: Provider::Codex,
            executable: Some(_test_executable()),
            configured_path: None,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "1.0.0".into()
            }
        }])
    );
    let dir_rev = dir_process.active_conversation().unwrap().revision();
    let dir_binding = dir_process
        .active_conversation()
        .unwrap()
        .binding()
        .to_owned();
    let _ = _handle(
        &mut dir_process,
        Message::ViewEvent {
            request_id: "use-default-dir".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: dir_rev,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding: dir_binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "use-default-directory".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(_take_session_start(&mut dir_process).is_some());
}

#[test]
fn proxy_change_auto_restarts_idle_deferred_after_running_turn_and_queues_immediate_prompt() {
    use nanika_extension_chat::ProviderTurnOutcome;
    use nanika_extension_chat::session::SessionEvent;
    use nanika_protocol::{ConversationEvent, ExtensionConfiguration};

    let exe = _test_executable();
    let take_start_proxy = |process: &mut ChatProcess| {
        let active = process.active_owner();
        let proxy = process.effects().iter().find_map(|effect| match effect {
            ChatEffect::StartSession { owner, proxy, .. } if Some(*owner) == active => {
                Some(proxy.clone())
            }
            _ => None
        });
        let (_, _, initial) = _take_session_start(process).unwrap();
        (proxy.flatten(), initial)
    };

    // 1. Idle session automatically restarts after proxy change while keeping saved locator and executable.
    let mut process = _ready_codex();
    while _take_session_command(&mut process).is_some() {}
    let saved = process.state().saved.clone().unwrap();
    let mut cfg1 = configuration::configuration().into_values();
    cfg1.insert("chat.proxy".into(), "http://127.0.0.1:7895".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-idle".into(),
            configuration: ExtensionConfiguration::new(cfg1)
        }
    );
    assert!(_take_discovery(&mut process).is_none());
    assert!(_take_session_close(&mut process));
    let owner = process.active_owner().unwrap();
    process.on_session_closed(owner, None);
    let (proxy1, initial1) = take_start_proxy(&mut process);
    assert_eq!(proxy1.as_deref(), Some("http://127.0.0.1:7895"));
    assert_eq!(initial1, Some(saved.session));

    // 2. Active session with an in-flight prompt defers replacement until the turn completes.
    let binding2 = process.active_conversation().unwrap().binding().to_owned();
    let rev2 = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "turn-in-flight".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision: rev2,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding: binding2,
                    submission_id: 2.try_into().unwrap(),
                    control_id: "composer".into(),
                    text: "Still streaming".into()
                }
            }
        }
    );
    assert!(_take_session_command(&mut process).is_some());
    let mut cfg2 = configuration::configuration().into_values();
    cfg2.insert("chat.proxy".into(), "http://127.0.0.1:7896".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-busy".into(),
            configuration: ExtensionConfiguration::new(cfg2)
        }
    );
    assert!(_take_discovery(&mut process).is_none());
    assert!(!_take_session_close(&mut process));
    assert!(
        process
            .active_session()
            .unwrap()
            .conversation
            .connection_changed
    );
    _send_active_event(
        &mut process,
        SessionEvent::Finished {
            submission: 2,
            result: Ok(ProviderTurnOutcome::Completed)
        }
    );
    assert!(_take_session_close(&mut process));
    process.on_session_closed(owner, None);
    let (proxy2, _) = take_start_proxy(&mut process);
    assert_eq!(proxy2.as_deref(), Some("http://127.0.0.1:7896"));
    let _ = exe;

    // 3. Submitting while the worker is Restarting after a proxy edit queues the prompt for the restarted worker.
    let mut cfg3 = configuration::configuration().into_values();
    cfg3.insert("chat.proxy".into(), "http://127.0.0.1:7897".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-immediate".into(),
            configuration: ExtensionConfiguration::new(cfg3)
        }
    );
    assert!(_take_discovery(&mut process).is_none());
    assert!(_take_session_close(&mut process));
    let binding3 = process.active_conversation().unwrap().binding().to_owned();
    let rev3 = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "send-immediate".into(),
            generation: 2,
            view_id: "conversation".into(),
            revision: rev3,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding: binding3,
                    submission_id: 3.try_into().unwrap(),
                    control_id: "composer".into(),
                    text: "Use new proxy now".into()
                }
            }
        }
    );
    assert!(_take_session_command(&mut process).is_none());
    process.on_session_closed(owner, None);
    let (proxy3, _) = take_start_proxy(&mut process);
    assert_eq!(proxy3.as_deref(), Some("http://127.0.0.1:7897"));
    assert!(matches!(
        _take_session_command(&mut process),
        Some(nanika_extension_chat::session::SessionCommand::Prompt { submission: 3, .. })
    ));
}

#[test]
fn settings_test_proxy_action_emits_effect_and_replies_structured_result() {
    use nanika_protocol::ExtensionConfiguration;

    let mut process = _ready_codex();
    while _take_reply(&mut process).is_some() {}
    process.effects_mut().clear();
    // Unconfigured proxy returns proxy_not_configured.
    let reply = _handle(
        &mut process,
        Message::Invoke {
            request_id: "test-empty".into(),
            generation: 1,
            entry_id: nanika_protocol::SETTINGS_ENTRY_ID.into(),
            action_id: "chat.test-proxy".into()
        }
    );
    assert!(matches!(
        reply,
        Some(Message::Error {
            request_id: Some(id),
            error
        }) if id == "test-empty" && error.code == "proxy_not_configured"
    ));

    let mut invalid = configuration::configuration().into_values();
    invalid.insert("chat.proxy".into(), "http://localhost:8888".into());
    invalid.insert("chat.codex.proxy".into(), "bad://secret".into());
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "invalid-proxy".into(),
                configuration: ExtensionConfiguration::new(invalid)
            }
        ),
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(matches!(_handle(&mut process, Message::Invoke {
        request_id: "test-invalid".into(),
        generation: 1,
        entry_id: nanika_protocol::SETTINGS_ENTRY_ID.into(),
        action_id: "chat.codex.test-proxy".into()
    }), Some(Message::Error { error, .. }) if error.code == "invalid_proxy" && error.detail.is_none()));

    // Configured proxy emits ChatEffect::TestProxy and maps Ok/Err completions cleanly.
    let mut cfg = configuration::configuration().into_values();
    cfg.insert("chat.proxy".into(), "http://127.0.0.1:8888".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-test".into(),
            configuration: ExtensionConfiguration::new(cfg)
        }
    );
    while _take_reply(&mut process).is_some() {}
    process.effects_mut().clear();

    _handle(
        &mut process,
        Message::Invoke {
            request_id: "test-ok".into(),
            generation: 2,
            entry_id: nanika_protocol::SETTINGS_ENTRY_ID.into(),
            action_id: "chat.test-proxy".into()
        }
    );
    assert!(process.effects().iter().any(|effect| matches!(
        effect,
        ChatEffect::TestProxy { request_id, generation: 2, proxy }
            if request_id == "test-ok" && proxy == "http://127.0.0.1:8888"
    )));
    process.effects_mut().clear();

    process.on_proxy_tested("test-ok".into(), 2, Ok(7));
    assert!(matches!(
        _take_reply(&mut process),
        Some(Message::Result { request_id, generation: 2, .. }) if request_id == "test-ok"
    ));

    process.on_proxy_tested("test-fail".into(), 3, Err("127.0.0.1:8888: refused".into()));
    assert!(matches!(
        _take_reply(&mut process),
        Some(Message::Error { request_id: Some(id), error })
            if id == "test-fail" && error.code == "proxy_unreachable"
    ));
}

#[test]
fn per_provider_proxy_test_does_not_fallback_and_diagnosed_sanitizes_credentials() {
    use nanika_extension_chat::session::SessionEvent;
    use nanika_protocol::ExtensionConfiguration;

    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();
    let mut cfg = configuration::configuration().into_values();
    cfg.insert(
        "chat.proxy".into(),
        "http://secretuser:secretpass@127.0.0.1:8888/proxy".into()
    );
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-cred".into(),
            configuration: ExtensionConfiguration::new(cfg)
        }
    );
    if _take_session_close(&mut process) {
        process.on_session_closed(owner, None);
    }
    let _ = _take_session_start(&mut process);
    process.effects_mut().clear();

    // Per-provider test-proxy must not fall back to chat.proxy when override is empty.
    let reply = _handle(
        &mut process,
        Message::Invoke {
            request_id: "test-codex-empty".into(),
            generation: 1,
            entry_id: nanika_protocol::SETTINGS_ENTRY_ID.into(),
            action_id: "chat.codex.test-proxy".into()
        }
    );
    assert!(matches!(
        reply,
        Some(Message::Error {
            request_id: Some(id),
            error
        }) if id == "test-codex-empty" && error.code == "proxy_not_configured"
    ));

    let raw_error = "API Error: Connection refused (ECONNREFUSED)";
    process.on_session_event(
        owner,
        SessionEvent::Failed {
            operation: "turn",
            error: raw_error.into()
        }
    );
    assert!(process.effects().iter().any(|effect| matches!(
        effect,
        ChatEffect::DiagnoseProxy { owner: effect_owner, proxy, error }
            if *effect_owner == owner
                && proxy == "http://secretuser:secretpass@127.0.0.1:8888/proxy"
                && error == raw_error
    )));
    process.effects_mut().clear();

    let before_rev = process.active_conversation().unwrap().revision();
    process.on_proxy_diagnosed(
        owner,
        "http://secretuser:secretpass@127.0.0.1:8888/proxy".into(),
        raw_error.into(),
        false
    );
    assert!(process.active_conversation().unwrap().revision() > before_rev);
    let messages = _transcript_messages(&process);
    let explanation = messages.last().unwrap().explanation.as_ref().unwrap();
    let serialized = serde_json::to_string(explanation).unwrap();
    assert!(!serialized.contains("secretuser"));
    assert!(!serialized.contains("secretpass"));
    assert!(serialized.contains("http://127.0.0.1:8888"));
}

#[test]
fn disabling_provider_or_invalid_executable_closes_stale_worker_and_rejects_prompts() {
    use nanika_protocol::{ConversationEvent, ExtensionConfiguration, Message, ViewEvent};

    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();

    // Disable Codex while its idle Running worker is open -> close stale worker and enter Retiring.
    let mut disabled = configuration::configuration().into_values();
    disabled.insert("chat.codex.enabled".into(), serde_json::json!(false));
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-disable".into(),
            configuration: ExtensionConfiguration::new(disabled)
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(1);
        process.on_discovered(1, Ok(Vec::new()));
    }
    assert!(_take_session_close(&mut process));
    assert!(matches!(
        process.session(owner).unwrap().worker_state,
        SessionWorkerState::Retiring
    ));

    // Submitting a prompt afterward must fail instead of routing to the retiring stale worker.
    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "send-stale".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    control_id: "composer".into(),
                    submission_id: 2.try_into().unwrap(),
                    text: "stale prompt".into()
                }
            }
        }
    );
    assert!(reply.is_some());
    assert!(
        !process
            .active_conversation()
            .unwrap()
            .has_worker_in_flight_work()
    );
    assert!(!process.has_background_work());
    assert!(_take_session_command(&mut process).is_none());
    assert!(_take_session_start(&mut process).is_none());
}

#[test]
fn reopening_conversation_while_turn_in_flight_preserves_worker_without_reconnect() {
    use nanika_protocol::{ConversationEvent, ExtensionConfiguration, Message, ViewEvent};

    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();
    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "send-flight".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    control_id: "composer".into(),
                    submission_id: 2.try_into().unwrap(),
                    text: "long running".into()
                }
            }
        }
    );
    assert!(_take_session_command(&mut process).is_some());
    assert!(
        process
            .active_session()
            .unwrap()
            .conversation
            .has_worker_in_flight_work()
    );

    let mut proxy_cfg = configuration::configuration().into_values();
    proxy_cfg.insert(
        "chat.proxy".into(),
        serde_json::json!("http://127.0.0.1:8888")
    );
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-in-flight".into(),
            configuration: ExtensionConfiguration::new(proxy_cfg)
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(1);
        process.on_discovered(
            1,
            Ok(vec![nanika_extension_chat::ProviderInstallation {
                provider: nanika_extension_chat::Provider::Codex,
                detection: nanika_extension_chat::ProviderDetection::Detected {
                    version: "test".into()
                },
                configured_path: None,
                executable: Some(_test_executable())
            }])
        );
    }
    assert!(!_take_session_close(&mut process));

    // Hiding and reopening via providers -> open codex while work is in flight must not detach/restart.
    let _ = _handle(
        &mut process,
        Message::ViewClose {
            request_id: "hide".into(),
            view_id: "conversation".into()
        }
    );
    let _ = _handle(
        &mut process,
        Message::Invoke {
            request_id: "open-root".into(),
            generation: 1,
            entry_id: "chat".into(),
            action_id: nanika_protocol::VIEW_OPEN_ACTION_ID.into()
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(2);
        process.on_discovered(
            2,
            Ok(vec![nanika_extension_chat::ProviderInstallation {
                provider: nanika_extension_chat::Provider::Codex,
                detection: nanika_extension_chat::ProviderDetection::Detected {
                    version: "test".into()
                },
                configured_path: None,
                executable: Some(_test_executable())
            }])
        );
    }
    let providers_revision = process.providers_revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "reopen-codex".into(),
            generation: 1,
            view_id: "providers".into(),
            revision: providers_revision,
            event: nanika_protocol::ViewEvent::ActionInvoked {
                item_id: Some("codex".into()),
                action_id: "chat".into(),
                invocation: nanika_protocol::ActionInvocation::Explicit
            }
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(1);
        process.on_discovered(
            1,
            Ok(vec![nanika_extension_chat::ProviderInstallation {
                provider: Provider::Codex,
                detection: nanika_extension_chat::ProviderDetection::Detected {
                    version: "test".into()
                },
                configured_path: None,
                executable: Some(_test_executable())
            }])
        );
    }
    assert!(!_take_session_close(&mut process));
    assert!(_take_discovery(&mut process).is_none());
    assert_eq!(process.active_owner(), Some(owner));
    assert!(!matches!(
        process.session(owner).unwrap().worker_state,
        SessionWorkerState::Retiring
    ));
}

#[test]
fn restarting_close_mismatch_and_parked_idle_queued_work_settle_cleanly() {
    use nanika_extension_chat::{Provider, ProviderCapabilities};

    // Part A: Restarting session with error=None that cannot enter PendingStart settles work via disconnected.
    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();
    process.set_installations(Vec::new());
    let mut restarting = ChatConversation::new(Provider::Codex, 42, ProviderCapabilities::full());
    restarting.reopen();
    restarting.context_mut().directory = Some(std::env::temp_dir());
    let binding = restarting.binding().to_owned();
    let _ = restarting.event(nanika_protocol::ConversationEvent::TextSubmitted {
        binding,
        control_id: "composer".into(),
        submission_id: 2.try_into().unwrap(),
        text: "queued in restarting".into()
    });
    let restarting_owner = process.insert_test_session(
        Provider::Codex,
        restarting,
        SessionWorkerState::Restarting { initial: None },
        None
    );
    process.activate_session_for_test(restarting_owner);
    process.on_session_closed(restarting_owner, None);
    assert!(matches!(
        process.session(restarting_owner).unwrap().worker_state,
        SessionWorkerState::Idle
    ));
    assert!(
        !process
            .session(restarting_owner)
            .unwrap()
            .conversation
            .has_worker_in_flight_work()
    );

    // Part B: Parking an Idle session with queued work settles work and drops non-native session.
    let mut idle_conv = ChatConversation::new(Provider::Codex, 43, ProviderCapabilities::full());
    idle_conv.reopen();
    idle_conv.context_mut().directory = Some(std::env::temp_dir());
    let binding = idle_conv.binding().to_owned();
    let _ = idle_conv.event(nanika_protocol::ConversationEvent::TextSubmitted {
        binding,
        control_id: "composer".into(),
        submission_id: 3.try_into().unwrap(),
        text: "queued in idle".into()
    });
    let idle_owner =
        process.insert_test_session(Provider::Codex, idle_conv, SessionWorkerState::Idle, None);
    process.activate_session_for_test(idle_owner);
    let _ = process.park_active_for_test();
    assert!(process.session(idle_owner).is_none());
    process.activate_session_for_test(owner);
    assert!(!process.has_background_work());
}

#[test]
fn reverting_invalid_executable_rearms_connection_changed_recovery() {
    use nanika_protocol::{ExtensionConfiguration, Message};

    let mut process = _ready_codex();
    assert!(process.active_session().unwrap().executable.is_some());

    // Configure an invalid executable -> complete discovery -> worker closes cleanly and executable drops to None.
    let mut invalid = configuration::configuration().into_values();
    invalid.insert(
        "chat.codex.executable".into(),
        serde_json::json!("/nonexistent/codex-bin")
    );
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-invalid-exe".into(),
            configuration: ExtensionConfiguration::new(invalid)
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(1);
        process.on_discovered(1, Ok(Vec::new()));
    }
    assert!(_take_session_close(&mut process));
    _send_active_closed(&mut process, None);
    assert!(process.active_session().unwrap().executable.is_none());

    // Revert back to auto-detect ("") -> complete discovery -> executable recovers and arms recovery.
    let mut reverted = configuration::configuration().into_values();
    reverted.insert("chat.codex.executable".into(), serde_json::json!(""));
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-revert-exe".into(),
            configuration: ExtensionConfiguration::new(reverted)
        }
    );
    if _take_discovery(&mut process).is_some() {
        process.on_discovery_started(2);
        process.on_discovered(
            2,
            Ok(vec![nanika_extension_chat::ProviderInstallation {
                provider: nanika_extension_chat::Provider::Codex,
                detection: nanika_extension_chat::ProviderDetection::Detected {
                    version: "test".into()
                },
                configured_path: None,
                executable: Some(_test_executable())
            }])
        );
    }
    assert!(process.active_session().unwrap().executable.is_some());
    assert!(
        process.active_conversation().unwrap().connection_changed
            || _take_session_start(&mut process).is_some()
    );
}

#[test]
fn new_conversation_uses_fresh_temp_dir_after_history_session_across_all_providers() {
    use nanika_extension_chat::{Provider, ProviderDetection, ProviderInstallation};
    use nanika_protocol::{ActionInvocation, ConversationEvent, ExtensionConfiguration, View};

    let temp_root = std::env::temp_dir();
    let user_workspace = temp_root.join(format!("nanika-user-workspace-{}", std::process::id()));
    std::fs::create_dir_all(&user_workspace).unwrap();

    for provider in [Provider::Codex, Provider::Claude, Provider::Antigravity] {
        let mut values = configuration::configuration().into_values();
        values.insert("chat.directory".into(), serde_json::json!([]));
        let mut process = _init_process(ExtensionConfiguration::new(values));
        process.set_installations(vec![ProviderInstallation {
            provider,
            detection: ProviderDetection::Detected {
                version: "test".into()
            },
            configured_path: None,
            executable: Some(_test_executable())
        }]);
        process.connect_provider_for_test(provider).unwrap();
        process.active_conversation_mut().unwrap().reopen();

        let state_id = _state_request(&mut process);
        let mut saved = process.active_session().unwrap().selected.clone().unwrap();
        saved.session.session_id = "history-session-1".into();
        saved.session.directory = user_workspace.clone();
        process.handle(Message::StateResponse {
            request_id: state_id,
            response: nanika_protocol::ExtensionStateResponse::Read {
                schema_version: 1,
                revision: 1,
                value: serde_json::json!({ "selectedSession": saved })
            }
        });
        assert_eq!(_take_session_start(&mut process).unwrap().1, user_workspace);

        let conversation = process.active_conversation().unwrap();
        let revision = conversation.revision();
        let View::Conversation { conversation: view } = conversation.publication() else {
            panic!()
        };
        let _ = _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "new".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event: nanika_protocol::ViewEvent::Conversation {
                    event: ConversationEvent::ActionInvoked {
                        binding: view.binding,
                        submission_id: 1.try_into().unwrap(),
                        action_id: "new".into(),
                        invocation: ActionInvocation::Explicit
                    }
                }
            }
        );
        let new_dir = process
            .active_conversation()
            .unwrap()
            .context()
            .directory
            .clone()
            .expect("new conversation should assign a temporary working directory");
        assert_ne!(new_dir, user_workspace);
        assert_eq!(new_dir.parent(), Some(process.workspace_root()));
        assert!(
            crate::workspace_directory::is_owned(process.workspace_root(), &new_dir),
            "expected nanika workspace dir for {provider:?}, got {}",
            new_dir.display()
        );
        assert!(!new_dir.exists());
    }

    // Configured chat.directory overrides the previous history directory as well.
    let configured_dir = temp_root.join(format!("nanika-configured-dir-{}", std::process::id()));
    std::fs::create_dir_all(&configured_dir).unwrap();
    let mut values = configuration::configuration().into_values();
    values.insert("chat.directory".into(), serde_json::json!([configured_dir]));
    let mut process = _init_process(ExtensionConfiguration::new(values));
    process.set_installations(vec![ProviderInstallation {
        provider: Provider::Antigravity,
        detection: ProviderDetection::Detected {
            version: "test".into()
        },
        configured_path: None,
        executable: Some(_test_executable())
    }]);
    process
        .connect_provider_for_test(Provider::Antigravity)
        .unwrap();
    process.active_conversation_mut().unwrap().reopen();

    let state_id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "history-session-2".into();
    saved.session.directory = user_workspace.clone();
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 1,
            value: serde_json::json!({ "selectedSession": saved })
        }
    });
    let _ = _take_session_start(&mut process);
    let conversation = process.active_conversation().unwrap();
    let revision = conversation.revision();
    let View::Conversation { conversation: view } = conversation.publication() else {
        panic!()
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "new-configured".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: view.binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "new".into(),
                    invocation: ActionInvocation::Explicit
                }
            }
        }
    );
    assert_eq!(
        process
            .active_conversation()
            .unwrap()
            .context()
            .directory
            .as_ref(),
        Some(&configured_dir)
    );

    let _ = std::fs::remove_dir_all(&user_workspace);
    let _ = std::fs::remove_dir_all(&configured_dir);
}

#[test]
fn disabled_chat_gates_background_scan_and_starting_scan_blocks_duplicate_spawn() {
    use nanika_protocol::ExtensionConfiguration;

    let mut disabled = configuration::configuration().into_values();
    disabled.insert("chat.codex.enabled".into(), serde_json::json!(false));
    let mut process = _init_process(ExtensionConfiguration::new(disabled.clone()));
    let settings = ChatConfig::from_configuration(&ExtensionConfiguration::new(disabled.clone()))
        .resolved_provider_settings(Provider::Codex);
    process.insert_test_session(
        Provider::Codex,
        ChatConversation::new(Provider::Codex, 1, ProviderCapabilities::full()),
        SessionWorkerState::Idle,
        settings
    );
    // Changing unrelated config while the only session's provider is disabled must not scan.
    disabled.insert("chat.proxy".into(), "http://127.0.0.1:8888".into());
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-proxy-disabled".into(),
            configuration: ExtensionConfiguration::new(disabled)
        }
    );
    assert!(_take_discovery(&mut process).is_none());

    // Enabling Codex with missing executable triggers a scan and moves _ScanState to Starting.
    let mut enabled = configuration::configuration().into_values();
    enabled.insert("chat.codex.enabled".into(), serde_json::json!(true));
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-enable-codex".into(),
            configuration: ExtensionConfiguration::new(enabled)
        }
    );
    assert!(_take_discovery(&mut process).is_some());

    // Calling flush while _ScanState::Starting must not spawn a duplicate discovery.
    process.flush_for_test();
    assert!(_take_discovery(&mut process).is_none());
    process.on_discovery_started(1);
    assert!(process.providers_discovery_pending());
}

#[test]
fn resumable_event_ignores_mismatched_locator_and_saves_matching_locator() {
    use nanika_extension_chat::ProviderSessionSnapshot;
    use nanika_extension_chat::session::{SessionEvent, SessionLocator};

    let mut process = _ready_codex();
    let dir = std::env::temp_dir();
    _send_active_event(
        &mut process,
        SessionEvent::Created(
            Box::new(ProviderSessionSnapshot::new("sess-resumable")),
            dir.clone(),
            Vec::new()
        )
    );
    // Drain any initial state request created by SessionEvent::Created if present.
    let _ = _take_state_request(&mut process);

    // Stale/empty locator does not persist.
    _send_active_event(
        &mut process,
        SessionEvent::Resumable {
            locator: SessionLocator {
                session_id: String::new(),
                directory: dir.clone()
            }
        }
    );
    assert!(_take_state_request(&mut process).is_none());

    // Valid matching locator persists selectedSession.
    _send_active_event(
        &mut process,
        SessionEvent::Resumable {
            locator: SessionLocator {
                session_id: "sess-resumable".into(),
                directory: dir.clone()
            }
        }
    );
    let Some(Message::StateRequest {
        request: nanika_protocol::ExtensionStateRequest::Replace { value, .. },
        ..
    }) = _take_state_request(&mut process)
    else {
        panic!("expected Resumable to persist selectedSession")
    };
    assert_eq!(
        value["selectedSession"]["session"]["sessionId"],
        "sess-resumable"
    );

    // Valid but mismatched session_id does not persist or mutate selectedSession.
    _send_active_event(
        &mut process,
        SessionEvent::Resumable {
            locator: SessionLocator {
                session_id: "different-session".into(),
                directory: dir
            }
        }
    );
    assert!(_take_state_request(&mut process).is_none());
}

#[test]
fn stop_is_not_blocked_by_connection_changed_after_queued_prompt() {
    use nanika_protocol::{ConversationEvent, ViewEvent};

    let mut process = _ready_codex();
    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "turn-1".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    control_id: "composer".into(),
                    submission_id: 2.try_into().unwrap(),
                    text: "running turn".into()
                }
            }
        }
    );
    assert!(_take_session_command(&mut process).is_some());

    // Arm connection_changed, queue a configuration change + another prompt, then invoke stop.
    process
        .active_conversation_mut()
        .unwrap()
        .connection_changed = true;
    process
        .active_conversation_mut()
        .unwrap()
        .commands
        .push_back(nanika_extension_chat::session::SessionCommand::SetMode {
            mode: "auto".into()
        });
    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "stop-1".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 3.try_into().unwrap(),
                    action_id: "stop".into(),
                    invocation: nanika_protocol::ActionInvocation::Default
                }
            }
        }
    );
    assert!(matches!(
        _take_session_command(&mut process),
        Some(nanika_extension_chat::session::SessionCommand::Stop)
    ));
}

#[test]
fn idle_needs_directory_session_recovers_temp_dir_and_clears_needs_directory_on_prompt() {
    use nanika_protocol::{ConversationEvent, ViewEvent};

    let mut process = _codex_open_with_directory(None);
    let owner = process.active_owner().unwrap();
    process.on_session_closed(owner, None);
    let _ = _take_session_start(&mut process);
    process
        .active_conversation_mut()
        .unwrap()
        .choose_directory();
    assert!(process.active_conversation().unwrap().needs_directory());

    let (binding, revision) = {
        let conv = process.active_conversation().unwrap();
        (conv.binding().to_owned(), conv.revision())
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "recover-idle-dir".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::TextSubmitted {
                    binding,
                    control_id: "composer".into(),
                    submission_id: 1.try_into().unwrap(),
                    text: "hello after dir failure".into()
                }
            }
        }
    );
    assert!(!process.active_conversation().unwrap().needs_directory());
    assert!(
        process
            .active_conversation()
            .unwrap()
            .context()
            .directory
            .as_ref()
            .is_some_and(|dir| dir.is_absolute())
    );
    assert!(_take_session_start(&mut process).is_some());
}

fn _enter_codex_setup() -> ChatProcess {
    let mut process = _codex_open_with_directory(None);
    let state_id = _state_request(&mut process);
    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    process
}

#[test]
fn setup_view_prefetches_recent_history_silently_and_loads_selected_conversation() {
    use nanika_extension_chat::{ProviderHistoryEntry, ProviderHistoryPage, session::SessionEvent};
    use nanika_protocol::{ConversationEvent, ViewEvent};

    let mut process = _enter_codex_setup();
    process.open_providers_root();
    let owner = process.active_owner().unwrap();
    let (_, command) = _take_history_request(&mut process).expect("setup should prefetch history");
    assert!(matches!(
        command,
        nanika_extension_chat::session::SessionCommand::History { cursor: None, .. }
    ));
    let nanika_protocol::View::Conversation {
        conversation: loading_view
    } = process.active_conversation().unwrap().publication()
    else {
        panic!("expected conversation view")
    };
    let loading_setup = loading_view.setup.as_ref().unwrap();
    assert!(loading_setup.recent_loading.is_some());
    assert!(loading_setup.recent_section.is_none());
    // Re-flushing while request is in flight does not emit duplicate prefetch requests.
    process.flush_for_test();
    assert!(_take_history_request(&mut process).is_none());

    let temp_dir = process.workspace_root().join("legacy-session-1");
    let workspace_dir = std::env::temp_dir().join("nanika-project");
    let non_ephemeral_chat_dir = std::env::temp_dir().join("nanika-chat-ui");
    process.on_session_event(
        owner,
        SessionEvent::History(Ok(Box::new(ProviderHistoryPage {
            sessions: vec![
                ProviderHistoryEntry {
                    session_id: "sess-1".into(),
                    title: Some("Fix\n  login\tflow".into()),
                    cwd: temp_dir
                },
                ProviderHistoryEntry {
                    session_id: "sess-2".into(),
                    title: Some("Refactor setup card".into()),
                    cwd: workspace_dir.clone()
                },
                ProviderHistoryEntry {
                    session_id: "sess-3".into(),
                    title: None,
                    cwd: std::path::PathBuf::from("relative-ignored")
                },
                ProviderHistoryEntry {
                    session_id: "sess-4".into(),
                    title: Some("Fourth keeps real dir".into()),
                    cwd: non_ephemeral_chat_dir
                },
                ProviderHistoryEntry {
                    session_id: "sess-5".into(),
                    title: Some("Fifth ignored by cap".into()),
                    cwd: workspace_dir.clone()
                },
            ],
            next_cursor: None
        })))
    );

    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!("expected conversation view")
    };
    conversation.validate().unwrap();
    assert!(
        conversation
            .setup
            .as_ref()
            .unwrap()
            .recent_loading
            .is_none()
    );
    let recent = conversation
        .setup
        .as_ref()
        .and_then(|s| s.recent_section.as_ref())
        .expect("recent_section should populate after history arrival");
    assert_eq!(recent.items.len(), 3);
    assert_eq!(
        format!("{:?}", recent.items[0].title),
        "Literal(\"Fix login flow\")"
    );
    assert_eq!(
        format!("{:?}", recent.items[1].title),
        "Literal(\"Refactor setup card\")"
    );
    assert_eq!(
        format!("{:?}", recent.items[2].title),
        "Literal(\"Fourth keeps real dir\")"
    );
    let chosen_action_id = recent.items[1].action_id.clone();

    let (binding, revision) = (
        conversation.binding,
        process.active_conversation().unwrap().revision()
    );
    let response = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-recent".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: chosen_action_id,
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(matches!(
        response,
        Some(Message::ViewUpdated {
            effect: nanika_protocol::NavigationEffect::Promote { ref view_id },
            ..
        }) if view_id == "conversation"
    ));
    assert!(matches!(
        _take_session_start(&mut process),
        Some((_, _, Some(initial))) if initial.session_id == "sess-2" && initial.directory == workspace_dir
    ));

    // Silent failure leaves recent_section and recent_loading absent without recording an error.
    let mut failing = _enter_codex_setup();
    let failing_owner = failing.active_owner().unwrap();
    assert!(_take_history_request(&mut failing).is_some());
    failing.on_session_event(
        failing_owner,
        SessionEvent::History(Err(std::io::Error::other("network error")))
    );
    let nanika_protocol::View::Conversation { conversation } =
        failing.active_conversation().unwrap().publication()
    else {
        panic!("expected conversation view")
    };
    let setup = conversation.setup.unwrap();
    assert!(setup.recent_section.is_none());
    assert!(setup.recent_loading.is_none());
    assert_eq!(conversation.transcript.count, 0);
}

#[test]
fn setup_recent_cache_seeds_reopen_revalidates_and_handles_unavailable_cli_and_history_search() {
    use nanika_extension_chat::{ProviderHistoryEntry, ProviderHistoryPage, session::SessionEvent};
    use nanika_protocol::{ConversationEvent, ViewEvent};

    // 1. Setup prefetch completing after History search still preserves unfiltered items.
    let mut process = _enter_codex_setup();
    let owner = process.active_owner().unwrap();
    assert!(_take_history_request(&mut process).is_some());
    let binding = process.active_conversation().unwrap().binding().to_owned();
    let revision = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: 1.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let hist_rev = process.active_conversation().unwrap().revision();
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "search-history".into(),
            generation: 1,
            view_id: "history".into(),
            revision: hist_rev,
            event: ViewEvent::SearchChanged {
                text: "unrelated".into(),
                minimum_items: 1.try_into().unwrap()
            }
        }
    );
    // Initial unfiltered setup prefetch arrives while search query is active.
    let workspace_dir = std::env::temp_dir().join("nanika-cached-ws");
    process.on_session_event(
        owner,
        SessionEvent::History(Ok(Box::new(ProviderHistoryPage {
            sessions: vec![ProviderHistoryEntry {
                session_id: "sess-cached".into(),
                title: Some("Warm cached thread".into()),
                cwd: workspace_dir.clone()
            }],
            next_cursor: None
        })))
    );
    // Follow-up search request for "unrelated" starts; close history before returning to Setup.
    let _ = _take_history_request(&mut process);
    let _ = _handle(
        &mut process,
        Message::ViewClose {
            request_id: "close-history".into(),
            view_id: "history".into()
        }
    );
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!("expected conversation")
    };
    assert_eq!(
        conversation
            .setup
            .as_ref()
            .and_then(|s| s.recent_section.as_ref())
            .map(|s| s.items.len()),
        Some(1)
    );

    // 2. Closing and reopening Setup shows cached items immediately without spinner and revalidates.
    process.on_session_event(
        owner,
        SessionEvent::History(Ok(Box::new(ProviderHistoryPage {
            sessions: Vec::new(),
            next_cursor: None
        })))
    );
    let _ = _handle(
        &mut process,
        Message::ViewClose {
            request_id: "close-conv".into(),
            view_id: "conversation".into()
        }
    );
    process.active_conversation_mut().unwrap().reopen();
    process.flush_for_test();
    assert!(_take_history_request(&mut process).is_some());
    let nanika_protocol::View::Conversation { conversation } =
        process.active_conversation().unwrap().publication()
    else {
        panic!("expected conversation")
    };
    let setup = conversation.setup.as_ref().unwrap();
    assert!(setup.recent_section.is_some());
    assert!(setup.recent_loading.is_none());

    // 3. Clicking setup-recent-* when executable disappears leaves Setup visibly disconnected.
    let mut disconnected_process = _enter_codex_setup();
    let d_owner = disconnected_process.active_owner().unwrap();
    let _ = _take_history_request(&mut disconnected_process);
    disconnected_process.on_session_event(
        d_owner,
        SessionEvent::History(Ok(Box::new(ProviderHistoryPage {
            sessions: vec![ProviderHistoryEntry {
                session_id: "sess-fail".into(),
                title: Some("Unavailable CLI thread".into()),
                cwd: workspace_dir
            }],
            next_cursor: None
        })))
    );
    disconnected_process
        ._sessions
        .get_mut(d_owner)
        .unwrap()
        .executable = None;
    disconnected_process._catalog = Default::default();
    let nanika_protocol::View::Conversation { conversation } = disconnected_process
        .active_conversation()
        .unwrap()
        .publication()
    else {
        panic!("expected conversation")
    };
    let fail_id = conversation
        .setup
        .as_ref()
        .unwrap()
        .recent_section
        .as_ref()
        .unwrap()
        .items[0]
        .action_id
        .clone();
    let fail_revision = disconnected_process
        .active_conversation()
        .unwrap()
        .revision();
    let response = _handle(
        &mut disconnected_process,
        Message::ViewEvent {
            request_id: "open-missing-cli".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision: fail_revision,
            event: ViewEvent::Conversation {
                event: ConversationEvent::ActionInvoked {
                    binding: conversation.binding,
                    submission_id: 2.try_into().unwrap(),
                    action_id: fail_id,
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let Some(Message::ViewUpdated {
        view: Some(view), ..
    }) = response
    else {
        panic!("expected updated conversation view")
    };
    let nanika_protocol::View::Conversation { conversation } = view else {
        panic!("expected conversation view")
    };
    assert!(conversation.setup.is_none());
    assert!(conversation.transcript.count > 0);
}

#[test]
fn discovery_failure_while_restarting_preserves_retiring_until_worker_exits() {
    let mut process = _ready_codex();
    let owner = process.active_owner().unwrap();
    let mut restarting = ChatConversation::new(Provider::Codex, 55, ProviderCapabilities::full());
    restarting.reopen();
    restarting.context_mut().directory = Some(std::env::temp_dir());
    let retiring_owner = process.insert_test_session(
        Provider::Codex,
        restarting,
        SessionWorkerState::Restarting { initial: None },
        None
    );
    process.activate_session_for_test(retiring_owner);
    process.set_installations(Vec::new());
    process._entry_connecting = true;
    process._catalog.begin_scan();
    process.on_discovery_started(77);
    process.on_discovered(77, Err(std::io::Error::other("discovery offline")));
    assert!(matches!(
        process.session(retiring_owner).unwrap().worker_state,
        SessionWorkerState::Retiring
    ));
    process.on_session_closed(retiring_owner, None);
    assert!(matches!(
        process.session(retiring_owner).unwrap().worker_state,
        SessionWorkerState::Idle
    ));
    process.activate_session_for_test(owner);
}

#[test]
fn conversation_event_rejects_mismatched_view_id_without_mutating_open_child() {
    use nanika_protocol::ViewEvent;

    let mut process = _ready_codex();
    let (binding, revision, submission) = {
        let conversation = process.active_conversation().unwrap();
        (
            conversation.binding().to_owned(),
            conversation.revision(),
            conversation
                .last_operation_submission()
                .map_or(1, |id| id.get() + 1)
        )
    };
    let _ = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "open-history".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "history".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    let _ = _take_history_request(&mut process);
    let history_revision = process.active_conversation().unwrap().revision();
    let reply = _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "wrong-view".into(),
            generation: 1,
            view_id: "modes".into(),
            revision: history_revision,
            event: ViewEvent::SearchChanged {
                text: "pollute".into(),
                minimum_items: 1.try_into().unwrap()
            }
        }
    )
    .unwrap();
    assert!(matches!(
        reply,
        Message::Error {
            error,
            ..
        } if error.code == "invalid_view_event"
    ));
    let nanika_protocol::View::List { list } = process
        .active_conversation()
        .unwrap()
        .publication_for("history")
    else {
        panic!("expected history view")
    };
    assert!(list.search_text.is_empty());
}
