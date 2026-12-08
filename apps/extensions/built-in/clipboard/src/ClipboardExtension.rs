use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nanika_extension_sdk::{
    ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime, HostServiceClient,
    HostServiceMatch, HostServiceResolution, ListViewHelper, RuntimePaths
};
use nanika_protocol::{
    ExtensionConfiguration, HostServiceRequest, HostServiceResponse, Message, NavigationEffect,
    SourceRead, ViewEvent
};

use crate::{
    CLEAR_ACTION_ID, COPY_ACTION_ID, ClipboardConfig, ClipboardContentLease, ClipboardMonitor,
    ClipboardPresentation, ClipboardViewState, ClipboardWorker, FileIconWorker, VIEW_ID,
    read_range
};

struct ClipboardRuntime {
    worker: ClipboardWorker,
    monitor: ClipboardMonitor,
    icon_worker: FileIconWorker,
    notifications_enabled: Arc<AtomicBool>
}

pub(crate) struct ClipboardExtension {
    paths: RuntimePaths,
    // Drop `host` (and any in-flight `ClipboardContentLease`) before `runtime` shuts down its worker.
    host: HostServiceClient<(u64, ClipboardContentLease)>,
    runtime: Option<ClipboardRuntime>,
    view_state: Option<ClipboardPresentation>,
    #[cfg(test)]
    native_clipboard: bool
}

impl ClipboardExtension {
    pub(crate) fn new(paths: RuntimePaths) -> Self {
        Self {
            paths,
            host: HostServiceClient::new(),
            runtime: None,
            view_state: None,
            #[cfg(test)]
            native_clipboard: true
        }
    }

    #[cfg(test)]
    pub(crate) fn new_hermetic(paths: RuntimePaths) -> Self {
        Self {
            paths,
            runtime: None,
            view_state: None,
            host: HostServiceClient::new(),
            native_clipboard: false
        }
    }

    fn runtime(&self) -> &ClipboardRuntime {
        self.runtime
            .as_ref()
            .expect("clipboard runtime initialized")
    }
}

/// Runs the clipboard built-in extension against stdin/stdout.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let paths = RuntimePaths::from_env()?;
    ExtensionRuntime::run(ClipboardExtension::new(paths))
}

impl ExtensionHandler for ClipboardExtension {
    type Event = ();

    fn initialize(
        &mut self,
        _request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let config = ClipboardConfig::from_configuration(&configuration).map_err(|detail| {
            ExtensionError::protocol(
                "invalid_configuration",
                "error-invalid-configuration",
                Some(&detail)
            )
        })?;
        let notifications_enabled = Arc::new(AtomicBool::new(false));
        let callback_enabled = Arc::clone(&notifications_enabled);
        let invalidation_sender = ctx.sender();
        let view_invalidated: Arc<dyn Fn(nanika_protocol::TextInvalidation) + Send + Sync> =
            Arc::new(move |text| {
                if !callback_enabled.load(Ordering::Acquire) {
                    return;
                }
                if let Err(error) = invalidation_sender.send(&Message::ViewsChanged { text }) {
                    eprintln!("clipboard view invalidation failed: {error}");
                }
            });

        #[cfg(test)]
        let (worker, monitor) = if !self.native_clipboard {
            let worker = ClipboardWorker::spawn_without_native_clipboard(
                self.paths.database_path("clipboard.db"),
                self.paths.data_subdir("payloads"),
                config,
                Arc::clone(&view_invalidated)
            )
            .map_err(ExtensionError::fatal)?;
            let monitor = ClipboardMonitor::spawn_without_native_watcher(&worker);
            (worker, monitor)
        } else {
            let worker = ClipboardWorker::spawn(
                self.paths.database_path("clipboard.db"),
                self.paths.data_subdir("payloads"),
                config,
                Arc::clone(&view_invalidated)
            )
            .map_err(ExtensionError::fatal)?;
            let monitor = ClipboardMonitor::spawn(&worker).map_err(ExtensionError::fatal)?;
            (worker, monitor)
        };

        #[cfg(not(test))]
        let (worker, monitor) = {
            let worker = ClipboardWorker::spawn(
                self.paths.database_path("clipboard.db"),
                self.paths.data_subdir("payloads"),
                config,
                Arc::clone(&view_invalidated)
            )
            .map_err(ExtensionError::fatal)?;
            let monitor = ClipboardMonitor::spawn(&worker).map_err(ExtensionError::fatal)?;
            (worker, monitor)
        };

        let icon_worker = FileIconWorker::spawn(
            self.paths.icon_root(),
            Arc::new(move || view_invalidated(Default::default()))
        )
        .map_err(ExtensionError::fatal)?;
        self.runtime = Some(ClipboardRuntime {
            worker,
            monitor,
            icon_worker,
            notifications_enabled
        });
        Ok(())
    }

    fn on_initialized(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.runtime()
            .notifications_enabled
            .store(true, Ordering::Release);
        Ok(())
    }

    fn on_query(
        &mut self,
        request_id: String,
        generation: u64,
        _query: String,
        _incremental: bool,
        _cancelled: Arc<AtomicBool>,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send(&Message::Snapshot {
            replace: true,
            removed: Vec::new(),
            request_id,
            generation,
            complete: true,
            entries: Vec::new()
        })?;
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
        if entry_id == nanika_protocol::SETTINGS_ENTRY_ID && action_id == CLEAR_ACTION_ID {
            match self.runtime().worker.clear_all() {
                Ok(()) => ctx.send(&Message::Result {
                    request_id,
                    generation,
                    effect: NavigationEffect::None
                })?,
                Err(error) => {
                    return Err(ExtensionError::protocol(
                        "clipboard_history_clear_failed",
                        "error-clear-history",
                        Some(&error)
                    ));
                }
            }
            return Ok(());
        }
        if entry_id != VIEW_ID || action_id != nanika_protocol::VIEW_OPEN_ACTION_ID {
            return Err(ExtensionError::protocol(
                "unknown_action",
                "error-action-unavailable",
                Some("clipboard view or action does not exist")
            ));
        }
        let runtime = self.runtime();
        let mut presentation = runtime
            .worker
            .present(ClipboardViewState::new(), None)
            .map_err(|detail| {
                ExtensionError::protocol("view_failed", "error-open-history", Some(&detail))
            })?;
        presentation.decorate_icons(&|path| runtime.icon_worker.resolution(path));
        if let Err(detail) = presentation.view.validate() {
            return Err(ExtensionError::protocol(
                "view_failed",
                "error-open-history",
                Some(&detail)
            ));
        }
        ctx.send(&Message::Result {
            request_id,
            generation,
            effect: NavigationEffect::Push {
                view_id: VIEW_ID.to_owned(),
                revision: 1,
                view: Box::new(presentation.view.clone())
            }
        })?;
        runtime.icon_worker.schedule(presentation.icon_paths());
        self.view_state = Some(presentation);
        Ok(())
    }

    fn on_view_event(
        &mut self,
        request_id: String,
        generation: u64,
        view_id: String,
        revision: u64,
        event: ViewEvent,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if view_id != VIEW_ID {
            return Err(ExtensionError::protocol(
                "unsupported_message",
                "error-unsupported-message",
                Some("the clipboard extension received an unsupported message")
            ));
        }
        let Some(current) = self.view_state.as_ref() else {
            return Err(ExtensionError::protocol(
                "unknown_view",
                "error-history-changed",
                Some("clipboard view is not open")
            ));
        };
        if ListViewHelper::validate_revision(current.state.revision, revision).is_err() {
            return Err(ExtensionError::protocol(
                "stale_view",
                "error-history-changed",
                Some("clipboard view revision is stale")
            ));
        }
        let mut proposed = current.state.clone();
        let state = &mut proposed;
        let mut expected_collection_revision = None;
        let runtime = self.runtime();
        match event {
            ViewEvent::Resumed | ViewEvent::Invalidated => {}
            ViewEvent::SearchChanged {
                text,
                minimum_items
            } => {
                state.query = text;
                state.reset_results(minimum_items);
            }
            ViewEvent::SelectionChanged {
                collection_id,
                index
            } => {
                *state = current
                    .select_index(&collection_id, index)
                    .map_err(|detail| {
                        ExtensionError::protocol(
                            "invalid_selection",
                            "error-history-interaction",
                            Some(&detail)
                        )
                    })?;
                expected_collection_revision = Some(current.collection_revision);
            }
            ViewEvent::FilterChanged {
                filter_id,
                value,
                minimum_items
            } if filter_id == "contentType"
                && matches!(value.as_str(), "all" | "text" | "files" | "images") =>
            {
                state.content_type = value;
                state.reset_results(minimum_items);
            }
            ViewEvent::ListRangeChanged {
                collection_id,
                offset,
                count
            } => {
                read_range(state, &current.view, &collection_id, offset, count).map_err(
                    |detail| {
                        ExtensionError::protocol(
                            "invalid_view_range",
                            "error-history-interaction",
                            Some(&detail)
                        )
                    }
                )?;
                expected_collection_revision = Some(current.collection_revision);
            }
            ViewEvent::ActionInvoked {
                item_id, action_id, ..
            } if action_id == COPY_ACTION_ID => {
                if self.host.has_pending() {
                    return Err(ExtensionError::protocol(
                        "busy",
                        "error-busy",
                        Some("clipboard copy is already pending")
                    ));
                }
                let lease = item_id
                    .ok_or_else(|| "Clipboard item is missing.".to_owned())
                    .and_then(|id| runtime.worker.content(id))
                    .map_err(|detail| {
                        ExtensionError::protocol(
                            "unknown_action",
                            "error-action-unavailable",
                            Some(&detail)
                        )
                    })?;
                let clipboard_content = lease.content().clone();
                self.runtime().monitor.begin_internal_write();
                if let Err(error) = self.host.request(
                    &ctx.sender(),
                    request_id,
                    generation,
                    HostServiceRequest::WriteClipboard {
                        content: clipboard_content
                    },
                    (state.revision, lease)
                ) {
                    if let Err(message) = self.runtime().monitor.cancel_internal_write() {
                        eprintln!("clipboard capture recovery failed: {message}");
                    }
                    return Err(error.into());
                }
                return Ok(());
            }
            _ => {
                return Err(ExtensionError::protocol(
                    "invalid_view_event",
                    "error-history-interaction",
                    Some("clipboard view event is invalid")
                ));
            }
        }

        let next_revision = ListViewHelper::next_revision(state.revision).map_err(|detail| {
            ExtensionError::protocol(
                "view_revision_exhausted",
                "error-history-changed",
                Some(detail)
            )
        })?;
        state.revision = next_revision;
        let mut presentation = runtime
            .worker
            .present(proposed, expected_collection_revision)
            .map_err(|detail| {
                ExtensionError::protocol(
                    "view_update_failed",
                    "error-update-history",
                    Some(&detail)
                )
            })?;
        presentation.decorate_icons(&|path| runtime.icon_worker.resolution(path));
        if let Err(detail) = presentation.view.validate() {
            return Err(ExtensionError::protocol(
                "view_update_failed",
                "error-update-history",
                Some(&detail)
            ));
        }
        ctx.send(&Message::ViewUpdated {
            request_id,
            generation,
            view_id: VIEW_ID.to_owned(),
            revision: next_revision,
            effect: NavigationEffect::None,
            view: Some(presentation.view.clone())
        })?;
        runtime.icon_worker.schedule(presentation.icon_paths());
        self.view_state = Some(presentation);
        Ok(())
    }

    fn on_host_response(
        &mut self,
        request_id: String,
        parent_request_id: String,
        generation: u64,
        response: HostServiceResponse,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let HostServiceMatch {
            parent_request_id,
            generation,
            response,
            context: (revision, lease)
        } = match self
            .host
            .resolve(&request_id, &parent_request_id, generation, response)
        {
            HostServiceResolution::Matched(matched) => matched,
            HostServiceResolution::Mismatched | HostServiceResolution::Unknown => return Ok(())
        };
        let runtime = self.runtime();
        match response {
            HostServiceResponse::ClipboardWritten { revision: os_rev } => {
                drop(lease);
                if let Err(detail) = runtime.monitor.complete_internal_write(os_rev) {
                    ctx.send_error(
                        Some(parent_request_id),
                        "clipboard_monitor_failed",
                        "error-copied-monitor-failed",
                        Some(&detail)
                    )?;
                    return Ok(());
                }
                ctx.send(&Message::ViewUpdated {
                    request_id: parent_request_id,
                    generation,
                    view_id: VIEW_ID.to_owned(),
                    revision,
                    effect: NavigationEffect::Dismiss,
                    view: None
                })?;
            }
            HostServiceResponse::Failed { failure } => {
                drop(lease);
                if let Err(message) = runtime.monitor.cancel_internal_write() {
                    eprintln!("clipboard capture recovery failed: {message}");
                }
                ctx.send_protocol_error(
                    Some(parent_request_id),
                    failure.into_error("error-host-service")
                )?;
            }
            _ => {
                drop(lease);
                if let Err(message) = runtime.monitor.cancel_internal_write() {
                    eprintln!("clipboard capture recovery failed: {message}");
                }
                ctx.send_error(
                    Some(parent_request_id),
                    "invalid_host_response",
                    "error-invalid-response",
                    Some("unexpected host service response for clipboard")
                )?;
            }
        }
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
        if let SourceRead::Text(read) = read
            && view_id == VIEW_ID
            && self.view_state.is_some()
        {
            match self.runtime().worker.read_text(&read) {
                Ok(chunk) => {
                    ctx.send(&Message::TextReadResult {
                        request_id,
                        generation,
                        chunk: chunk.into()
                    })?;
                    return Ok(());
                }
                Err(detail) => {
                    return Err(ExtensionError::protocol(
                        "text_read_failed",
                        "error-text-read",
                        Some(&detail)
                    ));
                }
            }
        }
        Err(ExtensionError::protocol(
            "unsupported_message",
            "error-unsupported-message",
            Some("the clipboard extension received an unsupported message")
        ))
    }

    fn on_view_close(
        &mut self,
        request_id: String,
        view_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if view_id != VIEW_ID {
            return Err(ExtensionError::protocol(
                "unsupported_message",
                "error-unsupported-message",
                Some("the clipboard extension received an unsupported message")
            ));
        }
        self.runtime().worker.close_view().map_err(|detail| {
            ExtensionError::protocol("view_close_failed", "error-close-history", Some(&detail))
        })?;
        self.view_state = None;
        ctx.send(&Message::ViewClosed {
            request_id,
            view_id
        })?;
        Ok(())
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ClipboardConfig::from_configuration(&configuration)
            .and_then(|config| self.runtime().worker.apply_configuration(config))
            .map_err(|detail| {
                ExtensionError::protocol(
                    "configuration_apply_failed",
                    "error-apply-configuration",
                    Some(&detail)
                )
            })?;
        ctx.send(&Message::ConfigurationApplied { request_id })?;
        Ok(())
    }

    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(runtime) = self.runtime.take() {
            runtime
                .notifications_enabled
                .store(false, Ordering::Release);
            if self.host.drain().next().is_some()
                && let Err(message) = runtime.monitor.cancel_internal_write()
            {
                eprintln!("clipboard capture recovery failed: {message}");
            }
            let errors = [
                runtime.monitor.shutdown(),
                runtime.icon_worker.shutdown(),
                runtime.worker.shutdown()
            ]
            .into_iter()
            .filter_map(Result::err)
            .collect::<Vec<_>>();
            if !errors.is_empty() {
                return Err(std::io::Error::other(errors.join("; ")).into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
