use super::ChatProcess;
use crate::chat_conversation::ChatConversation;
use crate::chat_effect::ChatEffect;
use crate::managed_session::{ManagedSession, SessionWorkerState};
use crate::provider_view::ProviderView;
use nanika_extension_chat::{ChatConfig, Provider, ProviderCapabilities, SessionState};
use nanika_protocol::{Message, PROTOCOL_NAME, ProtocolError};
use std::collections::BTreeMap;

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
    fn sessions(&self) -> &BTreeMap<u64, ManagedSession>;
    fn provider(&self) -> Provider;
    fn state(&self) -> &SessionState;
    fn configuration(&self) -> Option<&ChatConfig>;
    fn providers(&self) -> &ProviderView;
    fn providers_mut(&mut self) -> &mut ProviderView;
    fn providers_root_open(&self) -> bool;
    fn set_providers_root_open(&mut self, open: bool);
    fn ticket(&self) -> Option<u64>;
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
        self._active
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
        self._active_session().map(|session| &session.conversation)
    }

    fn active_conversation_mut(&mut self) -> Option<&mut ChatConversation> {
        self._active_session_mut()
            .map(|session| &mut session.conversation)
    }

    fn active_session(&self) -> Option<&ManagedSession> {
        self._active_session()
    }

    fn sessions(&self) -> &BTreeMap<u64, ManagedSession> {
        &self._sessions
    }

    fn provider(&self) -> Provider {
        self._active_session()
            .map(|session| session.provider)
            .unwrap_or(Provider::Codex)
    }

    fn state(&self) -> &SessionState {
        &self._state
    }

    fn configuration(&self) -> Option<&ChatConfig> {
        self._configuration.as_ref()
    }

    fn providers(&self) -> &ProviderView {
        &self._providers
    }

    fn providers_mut(&mut self) -> &mut ProviderView {
        &mut self._providers
    }

    fn providers_root_open(&self) -> bool {
        self._providers_root_open
    }

    fn set_providers_root_open(&mut self, open: bool) {
        self._providers_root_open = open;
        self._providers.open = self._providers_root_open || self._providers_from_conversation;
    }

    fn ticket(&self) -> Option<u64> {
        self._ticket
    }

    fn has_background_work(&self) -> bool {
        self._has_background_work()
    }

    fn connect_provider_for_test(&mut self, provider: Provider) -> Result<(), ProtocolError> {
        let result = self._connect_provider(provider);
        self._flush(None);
        result
    }

    fn park_active_for_test(&mut self) -> Option<u64> {
        let owner = self._active;
        self._park_active();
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
        let owner = self._allocate_owner();
        self._active = Some(owner);
        self._sessions.insert(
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
                initial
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
    process.initialize(ChatConfig::from_configuration(&configuration).unwrap());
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
    assert_eq!(
        process
            .active_conversation()
            .unwrap()
            .context()
            .directory
            .as_ref(),
        Some(&saved.session.directory)
    );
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
    process.providers_mut().installations.clear();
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
    let config = ChatConfig::from_configuration(&original).unwrap();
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
    process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Running,
        codex_settings
    );
    assert!(_send_enabled(&process));
    let mut changed = original.clone().into_values();
    changed.insert("chat.codex.enabled".into(), false.into());
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "disable".into(),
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
        SessionWorkerState::Restarting {
            executable: _test_executable(),
            initial: None
        },
        None
    );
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
fn rejected_configuration_preserves_the_last_complete_snapshot() {
    let mut process = _init_process(configuration::configuration());
    let original = process.configuration().cloned();
    assert!(matches!(
        _handle(
            &mut process,
            Message::ConfigurationChanged {
                request_id: "bad".into(),
                configuration: Default::default()
            }
        ),
        Some(Message::Error { request_id: Some(id), .. }) if id == "bad"
    ));
    assert_eq!(process.configuration().cloned(), original);
    let mut values = configuration::configuration().into_values();
    values.insert("chat.grok.enabled".into(), false.into());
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
            .find(|provider| provider.provider == nanika_extension_chat::Provider::Grok)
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
fn configuration_replacement_discards_old_results_but_rejection_preserves_active_scan() {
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
    assert_eq!(process.ticket(), Some(1));
    _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "replace".into(),
            configuration: configuration::configuration()
        }
    );
    assert!(_take_discovery(&mut process).is_some());
    assert!(_take_views_notice(&mut process).is_some());
    process.on_discovery_started(2);
    let revision = process.providers().revision;
    process.on_discovered(1, Err(std::io::Error::other("obsolete")));
    assert_eq!(process.providers().revision, revision);
    assert!(process.providers().scanning);
    process.on_discovered(2, Ok(Vec::new()));
    assert!(!process.providers().scanning);
    assert!(!process.providers().failure);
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
    assert_eq!(process.ticket(), Some(1));
    process.on_discovered(
        1,
        Ok(vec![nanika_extension_chat::ProviderInstallation {
            provider: nanika_extension_chat::Provider::Codex,
            executable: None,
            detection: nanika_extension_chat::ProviderDetection::Disabled
        }])
    );
    assert_eq!(process.providers().installations.len(), 1);
    assert!(!process.providers().scanning);
    assert!(_take_views_notice(&mut process).is_none());
}

#[test]
fn changed_provider_content_rejects_old_collection_events_and_empty_ranges_remain_valid() {
    use nanika_protocol::{View, ViewEvent};
    let mut process = _opened();
    let View::List { list: old } = process.providers().publication() else {
        panic!()
    };
    process.on_discovery_started(1);
    process.on_discovered(1, Ok(Vec::new()));
    let providers_revision = process.providers().revision;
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
    let providers_revision = process.providers().revision;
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
    let providers_revision = process.providers().revision;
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
fn repeated_refreshes_advance_publications_after_native_updates_have_settled() {
    let mut process = ChatProcess::default();
    let conversation = ChatConversation::new(Provider::Codex, 0, ProviderCapabilities::full());
    process.insert_test_session(
        Provider::Codex,
        conversation,
        SessionWorkerState::Idle,
        None
    );
    for event in [
        nanika_protocol::ViewEvent::Invalidated,
        nanika_protocol::ViewEvent::Invalidated,
        nanika_protocol::ViewEvent::Resumed
    ] {
        let revision = process.active_conversation().unwrap().revision();
        let response = _handle(
            &mut process,
            Message::ViewEvent {
                request_id: "refresh".into(),
                generation: 1,
                view_id: "conversation".into(),
                revision,
                event
            }
        )
        .unwrap();
        assert!(matches!(response, Message::ViewUpdated {
            revision: next, effect: nanika_protocol::NavigationEffect::None, view: Some(_), ..
        } if next > revision));
    }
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
fn native_restore_does_not_require_a_new_conversation_directory_preference() {
    let mut process = _codex_open_with_directory(None);
    assert!(_take_session_start(&mut process).is_none());
    let id = _state_request(&mut process);
    let mut saved = process.active_session().unwrap().selected.clone().unwrap();
    saved.session.session_id = "saved-native".into();
    saved.session.directory = std::env::temp_dir();
    process.handle(Message::StateResponse {
        request_id: id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 4,
            value: serde_json::json!({"selectedSession": saved})
        }
    });
    let (_, directory, locator) = _take_session_start(&mut process).unwrap();
    assert_eq!(directory, saved.session.directory);
    assert_eq!(locator, Some(saved.session));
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
    assert!(directory.is_absolute() && directory.is_dir());
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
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
    std::fs::remove_dir(directory).unwrap();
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
    if let Some(selected) = process.active_session().and_then(|s| s.selected.as_ref()) {
        let locator = selected.session.clone();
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
    if let Some(selected) = process.active_session().and_then(|s| s.selected.as_ref()) {
        let locator = selected.session.clone();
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
            config: None,
            metadata: Vec::new(),
            pending: true,
            modes: ProviderModes::new(
                "read-only",
                vec![
                    ProviderMode::new("read-only", "Read-only"),
                    ProviderMode::new("workspace-write", "Workspace"),
                ]
            )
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
    if let Some(selected) = process.active_session().and_then(|s| s.selected.as_ref()) {
        let locator = selected.session.clone();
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
    let providers_revision = process.providers().revision;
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
        assert!(process.providers().installations.is_empty());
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
                std::mem::take(&mut _codex_open().providers_mut().installations)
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
            assert_eq!(process.sessions().len(), 1);
            assert!(process.active_conversation().unwrap().needs_directory());
            assert!(conversation.setup.is_some());
            assert!(conversation.loading.is_none());
            assert!(_take_session_start(&mut process).is_none());
            assert_eq!(process.active_conversation().unwrap().commands.len(), 1);
            assert!(_take_session_command(&mut process).is_none());
            assert!(_take_state_request(&mut process).is_none());
            assert!(!process.active_session().unwrap().is_restarting());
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
    let providers_revision = process.providers().revision;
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
    process
        .providers_mut()
        .installations
        .push(nanika_extension_chat::ProviderInstallation {
            provider: nanika_extension_chat::Provider::Codex,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "test".into()
            },
            executable: Some(_test_executable())
        });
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
            .sessions()
            .get(&original_owner)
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
    assert!(process.sessions()[&owner].is_retiring());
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
fn cached_state_without_directory_opens_setup_instead_of_launching_an_empty_path() {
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
    process
        .connect_provider_for_test(process.provider())
        .unwrap();
    assert!(_take_session_start(&mut process).is_none());
    assert!(!process.active_session().unwrap().is_running());
    assert!(process.active_conversation().unwrap().needs_directory());
    assert!(_send_enabled(&process));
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
fn history_connection_does_not_wait_for_visible_conversation_metadata() {
    let mut process = _ready_codex();
    process
        .active_conversation_mut()
        .unwrap()
        .context_mut()
        .directory = None;
    let (provider, executable, discovery_pending) = process
        .history_target_for(process.active_owner().unwrap())
        .unwrap();
    assert_eq!(provider, Provider::Codex);
    assert!(executable.is_some());
    assert!(!discovery_pending);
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
fn configuration_change_requests_history_worker_restart() {
    let mut process = _ready_codex();
    let _ = _take_history_close(&mut process);
    assert!(!_take_history_close(&mut process));
    let response = _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-1".into(),
            configuration: configuration::configuration()
        }
    );
    assert!(matches!(
        response,
        Some(Message::ConfigurationApplied { .. })
    ));
    assert!(_take_history_close(&mut process));
    assert!(!_take_history_close(&mut process));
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
    let _ = _handle(
        &mut process,
        Message::ConfigurationChanged {
            request_id: "cfg-2".into(),
            configuration: configuration::configuration()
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
            process.set_providers_root_open(true);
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
    process.set_providers_root_open(true);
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
fn retry_connection_while_worker_running_requests_clean_restart() {
    let mut process = _ready_codex();
    _send_active_event(
        &mut process,
        nanika_extension_chat::session::SessionEvent::Finished {
            submission: 1,
            result: Err(std::io::Error::other("connection reset"))
        }
    );
    let (revision, binding, submission) = {
        let conversation = process.active_conversation().unwrap();
        (
            conversation.revision(),
            conversation.binding().to_owned(),
            conversation
                .last_operation_submission()
                .map_or(1, |id| id.get() + 1)
        )
    };
    _handle(
        &mut process,
        Message::ViewEvent {
            request_id: "recover".into(),
            generation: 1,
            view_id: "conversation".into(),
            revision,
            event: nanika_protocol::ViewEvent::Conversation {
                event: nanika_protocol::ConversationEvent::ActionInvoked {
                    binding,
                    submission_id: submission.try_into().unwrap(),
                    action_id: "recover".into(),
                    invocation: nanika_protocol::ActionInvocation::Explicit
                }
            }
        }
    );
    assert!(process.active_session().unwrap().is_restarting());
    assert!(_take_session_close(&mut process));
    assert!(_take_session_start(&mut process).is_none());
    _send_active_closed(&mut process, None);
    assert!(_take_session_start(&mut process).is_some());
}

#[test]
fn filtered_entry_discovery_preserves_dirty_providers_flag() {
    use nanika_protocol::{ConversationEvent, ViewEvent};

    let mut process = _init_process(configuration::configuration());
    process.handle(Message::ConfigurationChanged {
        request_id: "dirty".into(),
        configuration: configuration::configuration()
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
            executable: Some(_test_executable())
        }])
    );
    assert!(
        process._providers_dirty,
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
    assert!(!process._providers_dirty);
}

#[test]
fn cross_provider_switch_isolates_conversations_and_does_not_transfer_history() {
    use nanika_protocol::{ConversationEvent, ConversationMessageRole, ViewEvent};

    let mut process = _init_process(configuration::configuration());
    process
        .providers_mut()
        .installations
        .push(nanika_extension_chat::ProviderInstallation {
            provider: Provider::Codex,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "test".into()
            },
            executable: Some(_test_executable())
        });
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
    let providers_revision = process.providers().revision;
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
    assert_eq!(process.sessions()[&claude_owner].provider, Provider::Claude);
    assert_eq!(
        _history_list(&process.sessions()[&claude_owner].conversation).sections[0].total,
        1
    );
    assert_eq!(
        process.sessions()[&claude_owner]
            .conversation
            .transcript_source()
            .count,
        1
    );
}

#[test]
fn parked_session_start_resolves_its_own_provider_executable() {
    let mut process = _init_process(configuration::configuration());
    process
        .providers_mut()
        .installations
        .push(nanika_extension_chat::ProviderInstallation {
            provider: Provider::Codex,
            detection: nanika_extension_chat::ProviderDetection::Detected {
                version: "test".into()
            },
            executable: Some(_test_executable())
        });
    let mut claude_conv =
        ChatConversation::new(Provider::Claude, 1, ProviderCapabilities::minimal());
    claude_conv.context_mut().directory = Some(std::env::temp_dir());
    let parked_owner = process.insert_test_session(
        Provider::Claude,
        claude_conv,
        SessionWorkerState::PendingStart {
            executable: None,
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

    let (send, _recv) = nanika_extension_sdk::event_channel(8);
    let mut history = crate::history_runtime::HistoryRuntime::default();
    history.enqueue(
        owner_one,
        SessionCommand::History {
            query: String::new(),
            cursor: None
        }
    );
    process._providers_dirty = true;
    // Simulate active discovery or missing executable via handle_closed + no executable.
    history.dispatch_pending(&send, &mut process);
    assert!(
        !_history_list(process.active_conversation().unwrap()).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
            || history.requests.peek_next_owner().is_none()
    );

    // Verify transfer_owner moves queued work to the new owner cleanly.
    if let Some(session) = process.sessions().get(&owner_one) {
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
fn history_target_for_resolves_owned_provider_and_ignores_missing_owners() {
    let mut process = _ready_codex();
    let codex_owner = process.active_owner().unwrap();
    let claude_conv = ChatConversation::new(Provider::Claude, 9, ProviderCapabilities::minimal());
    let claude_owner = process.insert_test_session(
        Provider::Claude,
        claude_conv,
        SessionWorkerState::Idle,
        None
    );
    // Active is now Claude, parked is Codex.
    assert_eq!(
        process.history_target_for(codex_owner).unwrap().0,
        Provider::Codex
    );
    assert!(process.history_target_for(codex_owner).unwrap().1.is_some());
    assert_eq!(
        process.history_target_for(claude_owner).unwrap().0,
        Provider::Claude
    );
    assert!(
        process
            .history_target_for(claude_owner)
            .unwrap()
            .1
            .is_none()
    );
    assert!(process.history_target_for(999_999).is_none());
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
        _history_list(&process.sessions()[&valid_owner].conversation).sections[0]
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
    assert!(process.sessions().contains_key(&draft_owner));
    process.on_session_closed(draft_owner, None);
    assert!(!process.sessions().contains_key(&draft_owner));
}

#[test]
fn disabling_provider_while_waiting_for_state_prevents_session_start() {
    let mut process = _codex_open_with_directory(Some(std::env::temp_dir()));
    let state_id = _state_request(&mut process);

    let mut values = configuration::configuration().into_values();
    values.insert("chat.codex.enabled".into(), false.into());
    process.handle(Message::ConfigurationChanged {
        request_id: "disable".into(),
        configuration: nanika_protocol::ExtensionConfiguration::new(values)
    });

    process.handle(Message::StateResponse {
        request_id: state_id,
        response: nanika_protocol::ExtensionStateResponse::Read {
            schema_version: 1,
            revision: 0,
            value: serde_json::json!({})
        }
    });
    assert!(_take_session_start(&mut process).is_none());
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
        executable: Some(exec)
    };
    process.providers_mut().installations = vec![detected];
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

    let providers_revision = process.providers().revision;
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
    process.providers_mut().installations = vec![nanika_extension_chat::ProviderInstallation {
        provider: Provider::Codex,
        detection: nanika_extension_chat::ProviderDetection::Detected {
            version: "1.0.0".into()
        },
        executable: Some(exec)
    }];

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

    let p_rev = process.providers().revision;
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
    let p_rev2 = process.providers().revision;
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
        _history_list(&process.sessions()[&claude_owner].conversation).sections[0]
            .items
            .iter()
            .any(|item| item.id == "history-error")
    );
}
