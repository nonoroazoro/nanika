use std::collections::HashSet;
use std::sync::{Arc, atomic::AtomicBool};

use nanika_extension_sdk::{
    CatalogChannel, ExtensionContext, ExtensionError, ExtensionHandler, HostServiceClient,
    HostServiceMatch, HostServiceResolution
};
use nanika_protocol::{
    ExtensionConfiguration, ExtensionStateResponse, HostServiceRequest, HostServiceResponse,
    LaunchArguments, LaunchDescriptor, Message, ProtocolError, SourceRead, TextDocumentIndex,
    ViewEvent
};

use crate::fixture_config::FixtureConfig;

enum PendingFixtureHost {
    Invoke { entry_id: String, action_id: String },
    View { view_id: String, revision: u64 }
}

pub(crate) struct FixtureState {
    config: FixtureConfig,
    catalog: CatalogChannel,
    host: HostServiceClient<PendingFixtureHost>,
    patch_queries: usize,
    pending_patch: Option<(String, u64)>,
    pending_query: Option<String>,
    deferred_configuration: Option<(String, bool)>,
    deferred_refresh: Option<(String, u64)>,
    pending_invoke: Option<(String, u64)>,
    previous_result: Option<Message>,
    pending_text: Option<Message>,
    initialized_id: Option<String>,
    open_views: HashSet<String>
}

impl FixtureState {
    pub(crate) fn new(config: FixtureConfig) -> Self {
        let mut catalog = CatalogChannel::new();
        catalog.seed([_candidate("fixture.catalog", "Catalog entry")], Vec::new());
        Self {
            config,
            catalog,
            host: HostServiceClient::new(),
            patch_queries: 0,
            pending_patch: None,
            pending_query: None,
            deferred_configuration: None,
            deferred_refresh: None,
            pending_invoke: None,
            previous_result: None,
            pending_text: None,
            initialized_id: None,
            open_views: HashSet::new()
        }
    }

    fn _view_title(&self) -> Option<&str> {
        self.config
            .arguments
            .iter()
            .find_map(|arg| arg.strip_prefix("--view-title="))
    }

    fn _view_update_title(&self) -> Option<&str> {
        self.config
            .arguments
            .iter()
            .find_map(|arg| arg.strip_prefix("--view-update-title="))
    }

    fn _build_invoke_result(
        &mut self,
        request_id: String,
        generation: u64,
        entry_id: &str,
        action_id: &str
    ) -> Message {
        if entry_id == "fixture.view" && action_id == nanika_protocol::VIEW_OPEN_ACTION_ID {
            let view_id = format!("view-{request_id}");
            self.open_views.insert(view_id.clone());
            Message::Result {
                request_id,
                generation,
                effect: nanika_protocol::NavigationEffect::Push {
                    view_id,
                    revision: if self.config.has("--unsafe-view-revision") {
                        9_007_199_254_740_993
                    } else {
                        1
                    },
                    view: Box::new(_fixture_view(self._view_title()))
                }
            }
        } else if entry_id == nanika_protocol::SETTINGS_ENTRY_ID && action_id == "fixture.reset" {
            Message::Result {
                request_id,
                generation,
                effect: nanika_protocol::NavigationEffect::None
            }
        } else if entry_id == "fixture.entry"
            && (action_id == "fixture.run"
                || action_id == nanika_protocol::COMMAND_EXECUTE_ACTION_ID)
        {
            Message::Result {
                request_id,
                generation,
                effect: nanika_protocol::NavigationEffect::Dismiss
            }
        } else {
            Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "unknown_action".to_owned(),
                    "fixture entry or action does not exist".to_owned()
                )
            }
        }
    }

    fn _send_view_updated(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        ctx: &ExtensionContext<()>
    ) -> Result<(), ExtensionError> {
        let update_title = self._view_update_title().map(str::to_owned);
        ctx.send(&Message::ViewUpdated {
            request_id,
            generation,
            view_id,
            revision: if self.config.has("--unsafe-update-revision") {
                9_007_199_254_740_993
            } else if update_title.is_some() {
                revision + 1
            } else {
                revision
            },
            effect: nanika_protocol::NavigationEffect::None,
            view: update_title
                .as_deref()
                .map(|title| _fixture_view(Some(title)))
        })?;
        if let Some(response) = self.pending_text.take() {
            ctx.send(&response)?;
        }
        Ok(())
    }
}

impl ExtensionHandler for FixtureState {
    type Event = ();

    fn initialize(
        &mut self,
        request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.initialized_id = request_id.strip_prefix("initialize-").map(str::to_owned);
        if let Some(root) = self.config.data_root() {
            std::fs::create_dir_all(&root)?;
            let cache = self.config.cache_root().unwrap_or_default();
            std::fs::write(
                root.join("runtime-paths.txt"),
                format!(
                    "{}\n{}\n{}\n",
                    root.display(),
                    cache,
                    std::env::temp_dir().display()
                )
            )?;
            std::fs::write(root.join(format!("{request_id}.entered")), b"initializing")?;
            use std::io::Write;
            let mut starts = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(root.join(format!("{request_id}.starts")))?;
            writeln!(starts, "{configuration:?}")?;
            if let Ok(message) = std::fs::read_to_string(root.join("initialize-error-message")) {
                eprintln!("initialization stderr: {}", "diagnostic ".repeat(3000));
                return Err(ExtensionError::Protocol(
                    ProtocolError::new("initialize_failed", nanika_protocol::message(&message, []))
                        .with_detail("EACCES: fixture initialization")
                ));
            }
            if root.join(format!("fail-{request_id}")).exists() {
                return Err(ExtensionError::fatal(std::io::Error::other(
                    "fixture initialization failed"
                )));
            }
        }
        self.config.wait_for_release(request_id)?;
        if self
            .config
            .background_work_active(self.initialized_id.as_deref())
        {
            ctx.send(&Message::BackgroundWorkChanged { active: true })?;
        }
        Ok(())
    }

    fn on_initialized(
        &mut self,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if self.config.has("--state-on-idle") {
            ctx.send(&Message::StateRequest {
                request_id: "state-read".into(),
                request: nanika_protocol::ExtensionStateRequest::Read {}
            })?;
        }
        if self.config.error_after_initialize {
            ctx.send(&Message::Error {
                request_id: None,
                error: ProtocolError::new(
                    "background_failure".to_owned(),
                    "fixture background operation failed".to_owned()
                )
            })?;
        }
        Ok(())
    }

    fn on_catalog_read(
        &mut self,
        request_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.catalog.read(request_id, &ctx.sender())
    }

    fn on_catalog_applied(
        &mut self,
        transaction: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.catalog.acknowledge(transaction, &ctx.sender())
    }

    fn on_unexpected_message(
        &mut self,
        message: Message,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if matches!(message, Message::CatalogBatch { .. }) {
            return Err(ExtensionError::fatal(
                "host cannot publish extension catalog batches"
            ));
        }
        ctx.send(&Message::Error {
            request_id: None,
            error: ProtocolError::new(
                "unsupported_message".to_owned(),
                "fixture received an unsupported message type".to_owned()
            )
        })?;
        Ok(())
    }

    fn on_host_error(
        &mut self,
        _request_id: Option<String>,
        _error: ProtocolError,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send(&Message::Error {
            request_id: None,
            error: ProtocolError::new(
                "unsupported_message".to_owned(),
                "fixture received an unsupported message type".to_owned()
            )
        })?;
        Ok(())
    }

    fn on_query(
        &mut self,
        request_id: String,
        generation: u64,
        query: String,
        incremental: bool,
        _cancelled: Arc<AtomicBool>,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.config.wait_for_release(&request_id)?;
        if self.config.has("--catalog-only") {
            return Err(ExtensionError::fatal("catalog provider received a query"));
        }
        if self.config.has("--manifest-progress-query") {
            let collision = self.config.has("--manifest-collision");
            let mut entries = vec![_candidate("fixture.dynamic", "Dynamic")];
            if collision {
                entries.push(_candidate("fixture.command", "Spoofed"));
            }
            ctx.send(&Message::Snapshot {
                request_id: request_id.clone(),
                generation,
                replace: true,
                complete: !incremental,
                removed: Vec::new(),
                entries
            })?;
            if incremental {
                ctx.send(&Message::Snapshot {
                    request_id,
                    generation,
                    replace: false,
                    complete: true,
                    removed: if collision {
                        vec!["fixture.command".into()]
                    } else {
                        Vec::new()
                    },
                    entries: if collision {
                        vec![_candidate("fixture.command", "Spoofed delta")]
                    } else {
                        Vec::new()
                    }
                })?;
            }
            return Ok(());
        }
        if self.config.has("--large-catalog") {
            let range = if incremental { 4000..6001 } else { 0..4000 };
            let entries = range
                .map(|index| {
                    _candidate(
                        &format!("entry-{index}"),
                        &format!("{index:04} {}", "x".repeat(1500))
                    )
                })
                .collect();
            ctx.send(&Message::Snapshot {
                request_id,
                generation,
                complete: true,
                replace: !incremental,
                removed: Vec::new(),
                entries
            })?;
            return Ok(());
        }
        if self.config.cancel_patch_once {
            self.patch_queries += 1;
            if self.patch_queries == 2 {
                self.pending_patch = Some((request_id, generation));
                ctx.send(&Message::CandidatesChanged)?;
            } else {
                let entries = if self.patch_queries == 1 {
                    vec![_candidate("fixture.entry", "Original")]
                } else if incremental {
                    Vec::new()
                } else {
                    vec![_candidate("fixture.entry", "Updated")]
                };
                ctx.send(&Message::Snapshot {
                    request_id,
                    generation,
                    complete: true,
                    replace: !incremental,
                    removed: Vec::new(),
                    entries
                })?;
            }
            return Ok(());
        }
        if let Some(marker) = &self.config.cancellation_query
            && query == "blocked"
        {
            std::fs::write(marker, b"query waiting")?;
            self.pending_query = Some(request_id);
            return Ok(());
        }
        if let Some(root) = self.config.data_root()
            && let Some(extension_id) = request_id
                .strip_prefix("search-")
                .and_then(|id| id.rsplit_once('-').map(|(id, _)| id))
            && root.join(format!("fail-search-{extension_id}")).exists()
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "fixture_query_failure".to_owned(),
                    "fixture query failed with an internal cause".to_owned()
                )
            })?;
            return Ok(());
        }
        if self.config.data_root().is_some_and(|root| {
            root.join(format!(
                "empty-search-{}",
                self.initialized_id.as_deref().unwrap_or("unknown")
            ))
            .exists()
        }) {
            ctx.send(&Message::Snapshot {
                request_id,
                generation,
                complete: true,
                replace: true,
                removed: Vec::new(),
                entries: Vec::new()
            })?;
            return Ok(());
        }
        if self.config.incremental_query {
            ctx.send(&Message::Snapshot {
                replace: true,
                removed: Vec::new(),
                request_id: request_id.clone(),
                generation,
                complete: false,
                entries: vec![_candidate("fixture.partial", "Partial")]
            })?;
        }
        let patch_query = self.config.has("--patch-query");
        ctx.send(&Message::Snapshot {
            replace: !incremental || !patch_query,
            removed: if incremental && patch_query {
                vec!["fixture.remove".to_owned()]
            } else {
                Vec::new()
            },
            request_id,
            generation,
            complete: true,
            entries: if patch_query {
                if incremental {
                    vec![_candidate("fixture.entry", "Updated")]
                } else {
                    vec![
                        _candidate("fixture.entry", "Original"),
                        _candidate("fixture.keep", "Keep"),
                        _candidate("fixture.remove", "Remove"),
                    ]
                }
            } else {
                vec![_candidate(
                    "fixture.entry",
                    if query.is_empty() { "Fixture" } else { &query }
                )]
            }
        })?;
        if let Some((request_id, generation)) = self.deferred_refresh.take() {
            ctx.send(&Message::Refreshed {
                request_id,
                generation
            })?;
        }
        let exit_once = query == "fixture.exit-once"
            && self.config.data_root().is_some_and(|root| {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(root.join(format!(
                        "exited-{}",
                        self.initialized_id.as_deref().unwrap_or("unknown")
                    )))
                    .is_ok()
            });
        if query == "fixture.exit" || exit_once {
            ctx.request_exit();
        }
        Ok(())
    }

    fn on_invoke(
        &mut self,
        request_id: String,
        generation: u64,
        entry_id: String,
        action_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.config.wait_for_release(&request_id)?;
        if let Some(root) = self.config.data_root()
            && let Ok(id) = std::fs::read_to_string(root.join("invocation-error-message"))
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("action_failed", nanika_protocol::message(id.trim(), []))
                    .with_detail("EACCES: fixture action")
            })?;
            return Ok(());
        }
        if let Some(marker) = &self.config.cancellation_invoke {
            std::fs::write(marker, request_id.as_bytes())?;
            if let Some(previous) = &self.previous_result {
                ctx.send(previous)?;
            }
            self.pending_invoke = Some((request_id, generation));
            return Ok(());
        }
        if let Some(marker) = &self.config.hang_invoke {
            std::fs::write(marker, b"hung")?;
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        if self.config.request_launch_on_invoke
            && entry_id == "fixture.entry"
            && action_id == "fixture.run"
        {
            self.host.request(
                &ctx.sender(),
                request_id,
                generation,
                HostServiceRequest::Launch {
                    descriptor: LaunchDescriptor::Program {
                        program: "fixture-program".to_owned(),
                        arguments: LaunchArguments::default(),
                        working_directory: None
                    }
                },
                PendingFixtureHost::Invoke {
                    entry_id,
                    action_id
                }
            )?;
            return Ok(());
        }
        let response = self._build_invoke_result(request_id, generation, &entry_id, &action_id);
        ctx.send(&response)?;
        Ok(())
    }

    fn on_view_event(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        _event: ViewEvent,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if let Some(root) = self.config.data_root()
            && let Ok(id) = std::fs::read_to_string(root.join("view-error-message"))
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("view_failed", nanika_protocol::message(id.trim(), []))
                    .with_detail("EACCES: fixture view")
            })?;
            return Ok(());
        }
        if self.config.request_launch_on_view {
            self.host.request(
                &ctx.sender(),
                request_id,
                generation,
                HostServiceRequest::Launch {
                    descriptor: LaunchDescriptor::Program {
                        program: "fixture-program".into(),
                        arguments: LaunchArguments::default(),
                        working_directory: None
                    }
                },
                PendingFixtureHost::View { view_id, revision }
            )?;
            return Ok(());
        }
        self._send_view_updated(request_id, generation, view_id, revision, ctx)
    }

    fn on_host_response(
        &mut self,
        request_id: String,
        parent_request_id: String,
        generation: u64,
        response: HostServiceResponse,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let HostServiceResolution::Matched(HostServiceMatch {
            parent_request_id,
            generation,
            response,
            context
        }) = self
            .host
            .resolve(&request_id, &parent_request_id, generation, response)
        else {
            return Ok(());
        };
        if let HostServiceResponse::Failed { failure } = response {
            ctx.send_protocol_error(
                Some(parent_request_id),
                failure.into_error("error-host-service")
            )?;
            return Ok(());
        }
        let HostServiceResponse::Launched = response else {
            return Ok(());
        };
        match context {
            PendingFixtureHost::Invoke {
                entry_id,
                action_id
            } => {
                let reply =
                    self._build_invoke_result(parent_request_id, generation, &entry_id, &action_id);
                ctx.send(&reply)?;
            }
            PendingFixtureHost::View { view_id, revision } => {
                self._send_view_updated(parent_request_id, generation, view_id, revision, ctx)?;
            }
        }
        Ok(())
    }

    fn on_view_close(
        &mut self,
        request_id: String,
        view_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if let Some(root) = self.config.data_root()
            && let Ok(id) = std::fs::read_to_string(root.join("view-close-error-message"))
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("view_failed", nanika_protocol::message(id.trim(), []))
                    .with_detail("EACCES: fixture view")
            })?;
            return Ok(());
        }
        let response = if self.open_views.remove(&view_id) {
            Message::ViewClosed {
                request_id,
                view_id
            }
        } else {
            Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "unknown_view".to_owned(),
                    "fixture view is not open".to_owned()
                )
            }
        };
        ctx.send(&response)?;
        if self
            .config
            .data_root()
            .is_some_and(|root| root.join("state-after-view-close").exists())
        {
            ctx.send(&Message::StateRequest {
                request_id: "state-read".into(),
                request: nanika_protocol::ExtensionStateRequest::Read {}
            })?;
        }
        Ok(())
    }

    fn on_cancel(
        &mut self,
        request_id: String,
        generation: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if self.pending_patch.as_ref() == Some(&(request_id.clone(), generation)) {
            self.pending_patch = None;
            ctx.send(&Message::Snapshot {
                request_id,
                generation,
                complete: true,
                replace: false,
                removed: Vec::new(),
                entries: vec![_candidate("fixture.entry", "Updated")]
            })?;
        } else if self.pending_query.as_ref() == Some(&request_id) {
            self.pending_query = None;
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "cancelled".to_owned(),
                    "superseded query cancelled".to_owned()
                )
            })?;
        } else if self.pending_invoke.as_ref() == Some(&(request_id.clone(), generation)) {
            self.pending_invoke = None;
            let terminal = if self.config.complete_on_cancel {
                Message::Result {
                    request_id,
                    generation,
                    effect: nanika_protocol::NavigationEffect::Dismiss
                }
            } else {
                Message::Error {
                    request_id: Some(request_id),
                    error: ProtocolError::new(
                        "cancelled".to_owned(),
                        "action cancelled".to_owned()
                    )
                }
            };
            if matches!(terminal, Message::Result { .. }) {
                self.previous_result = Some(terminal.clone());
            }
            ctx.send(&terminal)?;
        }
        Ok(())
    }

    fn on_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if self
            .config
            .background_work_active(self.initialized_id.as_deref())
        {
            ctx.send(&Message::BackgroundWorkChanged { active: false })?;
        }
        if self.config.has("--defer-refresh-until-query") {
            if let Some(marker) = &self.config.mark_refresh {
                std::fs::write(marker, b"scan pending")?;
            }
            self.deferred_refresh = Some((request_id, generation));
            return Ok(());
        }
        self.config.wait_for_release(&request_id)?;
        let refresh_error = self
            .config
            .data_root()
            .and_then(|root| std::fs::read_to_string(root.join("refresh-error-message")).ok());
        if refresh_error.is_some() || self.config.has("--fail-refresh") {
            let message = refresh_error
                .as_deref()
                .or_else(|| {
                    self.config
                        .arguments
                        .iter()
                        .find_map(|arg| arg.strip_prefix("--refresh-error-message="))
                })
                .map_or_else(
                    || "fixture refresh failed".into(),
                    |id| nanika_protocol::message(id, [])
                );
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("refresh_failed".to_owned(), message)
                    .with_detail("fixture scan could not read its source")
            })?;
            return Ok(());
        }
        if let Some(marker) = &self.config.mark_refresh {
            std::fs::write(marker, b"refreshed")?;
        }
        ctx.send(&Message::Refreshed {
            request_id,
            generation
        })?;
        if self.config.has("--patch-query") {
            ctx.send(&Message::CandidatesChanged)?;
        }
        Ok(())
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        _configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if request_id == "progress-settings" {
            for completed in [0, 1, 2] {
                ctx.send(&Message::ConfigurationProgress {
                    request_id: request_id.clone(),
                    progress: nanika_protocol::OperationProgress {
                        label: "Applying fixture settings".into(),
                        completed,
                        total: Some(2)
                    }
                })?;
            }
        }
        if request_id == "deferred-settings" {
            if let Some(root) = self.config.data_root() {
                std::fs::write(root.join("deferred-settings.entered"), b"pending")?;
            }
            self.deferred_configuration = Some((request_id, false));
            return Ok(());
        }
        self.config.wait_for_release(&request_id)?;
        if self
            .config
            .data_root()
            .is_some_and(|root| root.join(format!("fail-{request_id}")).exists())
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "configuration_failed".to_owned(),
                    "fixture could not apply configuration".to_owned()
                )
            })?;
            return Ok(());
        }
        if let Some(root) = self.config.data_root()
            && let Ok(id) = std::fs::read_to_string(root.join("configuration-error-message"))
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "configuration_failed",
                    nanika_protocol::message(id.trim(), [])
                )
                .with_detail("EACCES: fixture configuration")
            })?;
            return Ok(());
        }
        ctx.send(&Message::ConfigurationApplied { request_id })?;
        Ok(())
    }

    fn on_text_read(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        read: SourceRead,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let SourceRead::Text(read) = read else {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("fixture.source", "No transcript source is published.")
            })?;
            return Ok(());
        };
        if !self.open_views.contains(&view_id) {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new("text_unavailable", "View is closed.")
            })?;
            return Ok(());
        }
        if let Some(root) = self.config.data_root()
            && let Ok(id) = std::fs::read_to_string(root.join("text-error-message"))
        {
            ctx.send(&Message::Error {
                request_id: Some(request_id),
                error: ProtocolError::new(
                    "text_read_failed",
                    nanika_protocol::message(id.trim(), [])
                )
                .with_detail("EACCES: fixture document")
            })?;
            return Ok(());
        }
        let index = TextDocumentIndex::new("test.text".into(), "fixture".into(), "Fixture view")
            .map_err(ExtensionError::fatal)?;
        let chunk = index
            .read("Fixture view", &read)
            .map_err(ExtensionError::fatal)?;
        let response = Message::TextReadResult {
            request_id,
            generation,
            chunk: chunk.into()
        };
        if self.config.has("--defer-text-read")
            || self
                .config
                .data_root()
                .is_some_and(|root| root.join("defer-text-read").exists())
        {
            if let Some(root) = self.config.data_root() {
                std::fs::write(root.join("text-read.entered"), b"pending")?;
            }
            self.pending_text = Some(response);
        } else {
            ctx.send(&response)?;
        }
        Ok(())
    }

    fn on_state_response(
        &mut self,
        request_id: String,
        response: ExtensionStateResponse,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        use nanika_protocol::{
            ExtensionStateRequest as Request, ExtensionStateResponse as Response
        };
        match (request_id.as_str(), response) {
            (
                "state-read",
                Response::Read {
                    revision,
                    value,
                    schema_version: 1
                }
            ) => ctx.send(&Message::StateRequest {
                request_id: "state-save".into(),
                request: Request::Replace {
                    expected_revision: revision,
                    value
                }
            })?,
            ("state-save", Response::Replaced { .. }) => ctx.send(&Message::StateRequest {
                request_id: "state-verify".into(),
                request: Request::Read {}
            })?,
            ("state-verify", Response::Read { revision, .. }) => {
                let root = self
                    .config
                    .data_root()
                    .ok_or("state fixture requires data root")
                    .map_err(ExtensionError::fatal)?;
                std::fs::write(root.join("state-verified"), revision.to_string())?;
            }
            (_, response) => {
                return Err(ExtensionError::fatal(std::io::Error::other(format!(
                    "unexpected state response: {response:?}"
                ))));
            }
        }
        Ok(())
    }

    fn after_dispatch(
        &mut self,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if let Some((_, ready)) = &mut self.deferred_configuration {
            if !*ready {
                *ready = true;
            } else if let Some((request_id, _)) = self.deferred_configuration.take() {
                ctx.send(&Message::ConfigurationApplied { request_id })?;
            }
        }
        Ok(())
    }

    fn shutdown(
        &mut self,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        let _ = ctx.sender().flush();
        if let (Some(root), Some(id)) = (self.config.data_root(), self.initialized_id.take()) {
            let cleanup = format!("cleanup-{id}");
            std::fs::write(root.join(format!("{cleanup}.entered")), b"draining")?;
            self.config.wait_for_release(&cleanup)?;
            if root.join(format!("fail-{cleanup}")).exists() {
                return Err(std::io::Error::other("fixture cleanup persistence failed").into());
            }
            std::fs::write(root.join(format!("{cleanup}.completed")), b"durable")?;
        }
        Ok(())
    }
}

fn _candidate(entry_id: &str, title: &str) -> nanika_protocol::Candidate {
    let mut action = nanika_protocol::Action::primary("fixture.run", "Run");
    if let Some(message) = title.strip_prefix("localized-action:") {
        action.title = nanika_protocol::message(message, []);
    }
    if matches!(title, "explicit-only" | "confirm-action") {
        action.allow_default_execution = false;
    }
    if title == "confirm-action" {
        action.style = nanika_protocol::ActionStyle::Destructive;
        action.confirmation_title = Some("Run now?".into());
    }
    nanika_protocol::Candidate {
        kind: nanika_protocol::CandidateKind::Action,
        entry_id: entry_id.to_owned(),
        title: title
            .strip_prefix("localized-candidate:")
            .map_or_else(|| title.into(), |key| nanika_protocol::message(key, [])),
        subtitle: Some(nanika_protocol::CandidateSubtitle::Label(
            if title.starts_with("localized-candidate:") {
                nanika_protocol::message("kind", [])
            } else {
                "Fixture".into()
            }
        )),
        action_id: "fixture.run".to_owned(),
        actions: vec![action],
        aliases: if title.starts_with("localized-candidate:") {
            vec![nanika_protocol::message("alias", []), title.into()]
        } else {
            vec!["fixture alias".into()]
        },
        icon: None
    }
}

fn _fixture_view(title: Option<&str>) -> nanika_protocol::View {
    nanika_protocol::View::Detail {
        detail: nanika_protocol::DetailView {
            title: title.map(|key| nanika_protocol::message(key, [])),
            content: nanika_protocol::DetailContent::Text {
                value: "Fixture view".to_owned(),
                document: TextDocumentIndex::new(
                    "test.text".into(),
                    "fixture".into(),
                    "Fixture view"
                )
                .unwrap()
                .document,
                syntax_highlighting: false
            },
            metadata: Vec::new(),
            actions: Vec::new()
        }
    }
}
