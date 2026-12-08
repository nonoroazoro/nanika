//! Chat's ordinary extension boundary. The host never owns provider discovery or execution.
#[path = "ChatContext.rs"]
mod chat_context;
#[path = "ChatConversation.rs"]
mod chat_conversation;
#[path = "ChatEffect.rs"]
mod chat_effect;
#[path = "ChatEvent.rs"]
mod chat_event;
#[path = "ChatHistory.rs"]
mod chat_history;
#[path = "ChatMessage.rs"]
mod chat_message;
#[path = "ChatModels.rs"]
mod chat_models;
#[path = "ChatModes.rs"]
mod chat_modes;
#[path = "ChatPermission.rs"]
mod chat_permission;
#[path = "ChatProcess.rs"]
mod chat_process;
#[path = "ChatTool.rs"]
mod chat_tool;
#[path = "ConversationAction.rs"]
mod conversation_action;
mod default_directory;
#[path = "DiscoveryWorker.rs"]
mod discovery_worker;
#[path = "HistoryRequests.rs"]
mod history_requests;
#[path = "HistoryRuntime.rs"]
mod history_runtime;
#[path = "ManagedSession.rs"]
mod managed_session;
#[path = "ProviderView.rs"]
mod provider_view;
#[path = "SessionWorker.rs"]
mod session_worker;
#[path = "SubmissionTracker.rs"]
mod submission_tracker;
#[path = "TranscriptStore.rs"]
mod transcript_store;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, atomic::AtomicBool};
use std::time::Duration;

use chat_effect::ChatEffect;
use chat_event::ChatEvent;
use chat_process::ChatProcess;
use discovery_worker::DiscoveryWorker;
use history_runtime::HistoryRuntime;
use nanika_extension_chat::ChatConfig;
use nanika_extension_sdk::{ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime};
use nanika_platform::ExecutableResolver;
use nanika_protocol::{ExtensionConfiguration, ExtensionStateResponse, SourceRead, ViewEvent};
use session_worker::{SendCommandError, SessionWorker};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ExtensionRuntime::run(ChatExtension::default())
}

/// Thin runtime adapter connecting [`ChatProcess`] effects to SDK framing and provider workers.
#[derive(Default)]
pub(crate) struct ChatExtension {
    process: ChatProcess,
    discovery: Option<DiscoveryWorker>,
    sessions: BTreeMap<u64, SessionWorker>,
    history: HistoryRuntime,
    resolver: Option<ExecutableResolver>
}

impl ChatExtension {
    #[cfg(test)]
    pub(crate) fn with_resolver(resolver: ExecutableResolver) -> Self {
        Self {
            resolver: Some(resolver),
            ..Self::default()
        }
    }

    fn _flush_effects(
        &mut self,
        ctx: &mut ExtensionContext<ChatEvent>
    ) -> Result<(), ExtensionError> {
        loop {
            let effects = self.process.take_effects();
            let mut full_owners = BTreeSet::new();
            let mut full_commands = Vec::new();
            for effect in effects {
                match effect {
                    ChatEffect::SendMessage(message) => ctx.send(&message)?,
                    ChatEffect::StartDiscovery(configuration) => {
                        if let Some(discovery) = self.discovery.as_mut() {
                            let ticket = discovery
                                .request(configuration)
                                .map_err(ExtensionError::fatal)?;
                            self.process.on_discovery_started(ticket);
                        }
                    }
                    ChatEffect::CancelDiscovery => {
                        if let Some(discovery) = self.discovery.as_mut() {
                            discovery.cancel();
                        }
                    }
                    ChatEffect::StartSession {
                        owner,
                        provider,
                        executable,
                        directory,
                        initial
                    } => {
                        match SessionWorker::start(
                            owner,
                            provider,
                            executable,
                            directory,
                            initial,
                            ctx.event_sender()
                        ) {
                            Ok(worker) => {
                                self.sessions.insert(owner, worker);
                            }
                            Err(error) => {
                                self.process
                                    .on_session_closed(owner, Some(&error.to_string()));
                            }
                        }
                    }
                    ChatEffect::SendCommand { owner, command } => {
                        if full_owners.contains(&owner) {
                            full_commands.push((owner, command));
                            continue;
                        }
                        let result = match self.sessions.get_mut(&owner) {
                            Some(worker) => worker.send(command),
                            None => Err(SendCommandError::Disconnected(
                                command,
                                "Provider connection is unavailable.".to_owned()
                            ))
                        };
                        match result {
                            Ok(()) => {}
                            Err(SendCommandError::Full(command)) => {
                                full_owners.insert(owner);
                                full_commands.push((owner, command));
                            }
                            Err(SendCommandError::Disconnected(command, error)) => {
                                if self.process.is_session_running(owner) {
                                    self.process.command_failed(owner, command, &error);
                                }
                            }
                        }
                    }
                    ChatEffect::CloseSession { owner } => {
                        if let Some(worker) = self.sessions.get_mut(&owner) {
                            worker.close();
                        } else {
                            self.process.on_session_closed(owner, None);
                        }
                    }
                    ChatEffect::RequestHistory { owner, command } => {
                        self.history.enqueue(owner, command);
                    }
                    ChatEffect::TransferHistoryOwner { previous, current } => {
                        self.history.transfer_owner(previous, current);
                    }
                    ChatEffect::CloseHistory => {
                        self.history.close_worker();
                    }
                }
            }
            for (owner, command) in full_commands.into_iter().rev() {
                self.process.requeue_command(owner, command);
            }
            self.history
                .dispatch_pending(&ctx.event_sender(), &mut self.process);
            if !self.process.has_effects() {
                break;
            }
        }
        Ok(())
    }
}

impl ExtensionHandler for ChatExtension {
    type Event = ChatEvent;

    fn initialize(
        &mut self,
        _request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let Ok(configuration) = ChatConfig::from_configuration(&configuration) else {
            return Err(ExtensionError::protocol(
                "invalid_configuration",
                "error-invalid-configuration",
                None
            ));
        };
        let resolver = match self.resolver.take() {
            Some(resolver) => resolver,
            None => _default_resolver().map_err(ExtensionError::fatal)?
        };
        self.discovery = Some(
            DiscoveryWorker::start(resolver, ctx.event_sender()).map_err(ExtensionError::fatal)?
        );
        self.process.initialize(configuration);
        Ok(())
    }

    fn on_query(
        &mut self,
        request_id: String,
        generation: u64,
        _query: String,
        _incremental: bool,
        _cancelled: Arc<AtomicBool>,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process.query(request_id, generation);
        Ok(())
    }

    fn on_invoke(
        &mut self,
        request_id: String,
        generation: u64,
        entry_id: String,
        action_id: String,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process
            .invoke(request_id, generation, entry_id, action_id);
        Ok(())
    }

    fn on_view_event(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        event: ViewEvent,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process
            .view_event(request_id, generation, view_id, revision, event);
        Ok(())
    }

    fn on_view_close(
        &mut self,
        request_id: String,
        view_id: String,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process.view_close(request_id, view_id);
        Ok(())
    }

    fn on_text_read(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        read: SourceRead,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process
            .text_read(request_id, generation, view_id, read);
        Ok(())
    }

    fn on_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process.refresh(request_id, generation);
        Ok(())
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process
            .configuration_changed(request_id, configuration);
        Ok(())
    }

    fn on_state_response(
        &mut self,
        request_id: String,
        response: ExtensionStateResponse,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process.state_response(&request_id, response);
        Ok(())
    }

    fn on_event(
        &mut self,
        event: Self::Event,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        match event {
            ChatEvent::Discovered { ticket, result } => {
                self.process.on_discovered(ticket, result);
            }
            ChatEvent::Session { owner, event } => {
                self.process.on_session_event(owner, *event);
            }
            ChatEvent::SessionClosed { owner, error } => {
                // The terminal event is last in this worker's FIFO. Join it before
                // permitting an explicit restart, so stale results cannot cross owners.
                self.sessions.remove(&owner);
                self.process.on_session_closed(owner, error.as_deref());
            }
            ChatEvent::History { event } => {
                self.history.handle_event(*event, &mut self.process);
            }
            ChatEvent::HistoryClosed { error } => {
                self.history.handle_closed(error, &mut self.process);
            }
        }
        Ok(())
    }

    fn poll_timeout(&self) -> Option<Duration> {
        self.process.state_wait()
    }

    fn on_timeout(
        &mut self,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.process.on_state_timeout();
        self._flush_effects(ctx)
    }

    fn after_dispatch(
        &mut self,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self._flush_effects(ctx)
    }

    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.sessions.clear();
        self.history = HistoryRuntime::default();
        self.discovery = None;
        Ok(())
    }
}

fn _default_resolver() -> Result<ExecutableResolver, Box<dyn std::error::Error + Send + Sync>> {
    let home = directories::UserDirs::new()
        .ok_or("user home is unavailable")?
        .home_dir()
        .to_owned();
    Ok(ExecutableResolver {
        home,
        shell: std::env::var_os("SHELL").map(Into::into),
        search_path: std::env::var_os("PATH").unwrap_or_default(),
        path_extensions: std::env::var_os("PATHEXT").unwrap_or_default()
    })
}
