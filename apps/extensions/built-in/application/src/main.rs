use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use nanika_extension_application::{
    ApplicationConfig, ApplicationEntry, DiscoveryEvent, DiscoveryWorker
};
use nanika_extension_sdk::{
    CatalogChannel, ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime,
    HostServiceClient, HostServiceMatch, HostServiceResolution, RuntimePaths
};
use nanika_protocol::{ExtensionConfiguration, HostServiceResponse, Message, NavigationEffect};

struct PendingConfiguration {
    generation: u64,
    previous: ApplicationConfig
}

struct ApplicationExtension {
    paths: RuntimePaths,
    config: Option<Arc<RwLock<ApplicationConfig>>>,
    entries: Arc<RwLock<HashMap<String, ApplicationEntry>>>,
    worker: Option<DiscoveryWorker>,
    startup_pending: bool,
    catalog: CatalogChannel,
    refresh_requests: HashMap<String, (u64, u64)>,
    configuration_requests: HashMap<String, PendingConfiguration>,
    host: HostServiceClient<()>,
    latest_generation: u64
}

impl ApplicationExtension {
    fn new(paths: RuntimePaths) -> Self {
        Self {
            paths,
            config: None,
            entries: Arc::new(RwLock::new(HashMap::new())),
            worker: None,
            startup_pending: true,
            catalog: CatalogChannel::new(),
            refresh_requests: HashMap::new(),
            configuration_requests: HashMap::new(),
            host: HostServiceClient::new(),
            latest_generation: 1
        }
    }

    fn worker(&self) -> &DiscoveryWorker {
        self.worker
            .as_ref()
            .expect("application discovery worker initialized")
    }

    fn config(&self) -> &RwLock<ApplicationConfig> {
        self.config
            .as_ref()
            .expect("application configuration initialized")
    }
}

impl ExtensionHandler for ApplicationExtension {
    type Event = DiscoveryEvent;

    fn initialize(
        &mut self,
        _request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let initial_config =
            ApplicationConfig::from_configuration(&configuration).map_err(|error| {
                ExtensionError::protocol(
                    "invalid_configuration",
                    "error-invalid-configuration",
                    Some(&error.to_string())
                )
            })?;
        let config = Arc::new(RwLock::new(initial_config));
        let worker = DiscoveryWorker::spawn(
            self.paths.database_path("application.db"),
            self.paths.icon_root(),
            Arc::clone(&config),
            Arc::clone(&self.entries),
            ctx.event_sender()
        )?;
        self.config = Some(config);
        self.worker = Some(worker);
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

    fn on_prepare_entries(
        &mut self,
        generation: u64,
        entry_ids: Vec<String>,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.worker().prepare_entries(generation, entry_ids);
        Ok(())
    }

    fn on_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.latest_generation = self.latest_generation.max(generation);
        if self.startup_pending {
            self.refresh_requests.insert(request_id, (generation, 1));
            return Ok(());
        }
        self.latest_generation = self.latest_generation.saturating_add(1);
        let scan_generation = self.latest_generation;
        if let Err(message) = self
            .worker()
            .refresh(Some(request_id.clone()), scan_generation)
        {
            ctx.send_error(
                Some(request_id),
                "refresh_failed",
                "error-refresh-catalog",
                Some(&message)
            )?;
        } else {
            self.refresh_requests
                .insert(request_id, (generation, scan_generation));
        }
        Ok(())
    }

    fn on_cancel(
        &mut self,
        request_id: String,
        generation: u64,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if let Some((expected, scan)) = self.refresh_requests.get(&request_id)
            && *expected == generation
        {
            self.worker().cancel(*scan);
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
        self.latest_generation = self.latest_generation.max(generation);
        let descriptor = self
            .entries
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(&entry_id)
            .ok_or_else(|| "application entry or action does not exist".to_owned())
            .and_then(|entry| {
                entry
                    .host_request(&action_id)
                    .map_err(|error| error.to_string())
            })
            .map_err(|detail| {
                ExtensionError::protocol(
                    "unknown_action",
                    "error-action-unavailable",
                    Some(&detail)
                )
            })?;
        self.host
            .request(&ctx.sender(), request_id, generation, descriptor, ())?;
        Ok(())
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let updated = ApplicationConfig::from_configuration(&configuration).map_err(|error| {
            ExtensionError::protocol(
                "invalid_configuration",
                "error-invalid-configuration",
                Some(&error.to_string())
            )
        })?;
        let previous = {
            let mut current = self
                .config()
                .write()
                .unwrap_or_else(|error| error.into_inner());
            std::mem::replace(&mut *current, updated)
        };
        self.latest_generation = self.latest_generation.saturating_add(1);
        let scan_generation = self.latest_generation;
        match self
            .worker()
            .refresh(Some(request_id.clone()), scan_generation)
        {
            Ok(()) => {
                self.configuration_requests.insert(
                    request_id,
                    PendingConfiguration {
                        generation: scan_generation,
                        previous
                    }
                );
            }
            Err(message) => {
                *self
                    .config()
                    .write()
                    .unwrap_or_else(|error| error.into_inner()) = previous;
                ctx.send_error(
                    Some(request_id),
                    "configuration_apply_failed",
                    "error-apply-configuration",
                    Some(&message)
                )?;
            }
        }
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
        match self
            .host
            .resolve(&request_id, &parent_request_id, generation, response)
        {
            HostServiceResolution::Unknown => Ok(()),
            HostServiceResolution::Mismatched => {
                if let Some((parent, _, _)) = self.host.remove(&request_id) {
                    ctx.send_error(
                        Some(parent),
                        "invalid_host_response",
                        "error-invalid-host-response",
                        Some("host response does not match the pending application invocation")
                    )?;
                }
                Ok(())
            }
            HostServiceResolution::Matched(HostServiceMatch {
                parent_request_id,
                generation,
                response: HostServiceResponse::Launched | HostServiceResponse::PathRevealed,
                ..
            }) => {
                ctx.send(&Message::Result {
                    request_id: parent_request_id,
                    generation,
                    effect: NavigationEffect::Dismiss
                })?;
                Ok(())
            }
            HostServiceResolution::Matched(HostServiceMatch {
                parent_request_id,
                response: HostServiceResponse::Failed { failure },
                ..
            }) => {
                ctx.send_protocol_error(
                    Some(parent_request_id),
                    failure.into_error("error-host-service")
                )?;
                Ok(())
            }
            HostServiceResolution::Matched(HostServiceMatch {
                parent_request_id, ..
            }) => {
                ctx.send_error(
                    Some(parent_request_id),
                    "invalid_host_response",
                    "error-invalid-host-response",
                    Some("host response does not match the pending application invocation")
                )?;
                Ok(())
            }
        }
    }

    fn on_event(
        &mut self,
        event: Self::Event,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        match event {
            DiscoveryEvent::ScanProgress {
                request_id,
                progress
            } => {
                if self.configuration_requests.contains_key(&request_id) {
                    ctx.send(&Message::ConfigurationProgress {
                        request_id,
                        progress
                    })?;
                }
            }
            DiscoveryEvent::CatalogUpdated { entry_ids } => {
                let current = self
                    .entries
                    .read()
                    .unwrap_or_else(|error| error.into_inner());
                let updated = entry_ids
                    .iter()
                    .filter_map(|id| current.get(id))
                    .map(|entry| entry.candidate())
                    .collect::<Vec<_>>();
                let removed = entry_ids
                    .iter()
                    .filter(|id| !current.contains_key(*id))
                    .cloned()
                    .collect::<Vec<_>>();
                drop(current);
                self.catalog.update(updated, removed, &ctx.sender())?;
            }
            DiscoveryEvent::ScanFinished {
                request_id: Some(request_id),
                response_generation,
                result: Ok(report)
            } if self.configuration_requests.contains_key(&request_id) => {
                let pending = self
                    .configuration_requests
                    .remove(&request_id)
                    .expect("guarded configuration request must exist");
                if pending.generation != response_generation {
                    *self.config().write().unwrap_or_else(|e| e.into_inner()) = pending.previous;
                    ctx.send_error(
                        Some(request_id),
                        "configuration_apply_failed",
                        "error-apply-configuration",
                        Some("application scan returned the wrong configuration generation")
                    )?;
                } else if report.cancelled {
                    *self.config().write().unwrap_or_else(|e| e.into_inner()) = pending.previous;
                    ctx.send_error(
                        Some(request_id),
                        "configuration_apply_failed",
                        "error-apply-configuration",
                        Some("application scan was cancelled before configuration was applied")
                    )?;
                } else {
                    if !report.complete || report.warnings > 0 {
                        eprintln!(
                            "application configuration scan was incomplete with {} path errors",
                            report.warnings
                        );
                    }
                    ctx.send(&Message::ConfigurationApplied { request_id })?;
                }
            }
            DiscoveryEvent::ScanFinished {
                request_id: Some(request_id),
                response_generation,
                result: Ok(report)
            } if !report.cancelled => {
                let Some((generation, expected_scan)) = self.refresh_requests.remove(&request_id)
                else {
                    return Ok(());
                };
                if response_generation != expected_scan {
                    ctx.send_error(
                        Some(request_id),
                        "refresh_failed",
                        "error-refresh-catalog",
                        Some("application scan returned the wrong generation")
                    )?;
                    return Ok(());
                }
                if !report.complete || report.warnings > 0 {
                    eprintln!(
                        "application scan was incomplete with {} path errors",
                        report.warnings
                    );
                }
                // Refresh acknowledges completion; path failures stay in the scan log
                // and partial scan state instead of becoming user-facing errors.
                ctx.send(&Message::Refreshed {
                    request_id,
                    generation
                })?;
            }
            DiscoveryEvent::ScanFinished {
                request_id,
                response_generation: _,
                result: Err(message)
            } => {
                if let Some(request_id) = request_id {
                    if let Some(pending) = self.configuration_requests.remove(&request_id) {
                        *self.config().write().unwrap_or_else(|e| e.into_inner()) =
                            pending.previous;
                        ctx.send_error(
                            Some(request_id),
                            "configuration_apply_failed",
                            "error-apply-configuration",
                            Some(&message)
                        )?;
                    } else {
                        self.refresh_requests.remove(&request_id);
                        ctx.send_error(
                            Some(request_id),
                            "refresh_failed",
                            "error-refresh-catalog",
                            Some(&message)
                        )?;
                    }
                }
                return Err(ExtensionError::fatal(std::io::Error::other(format!(
                    "application discovery failed: {message}"
                ))));
            }
            DiscoveryEvent::ScanFinished {
                request_id,
                result: Ok(report),
                ..
            } => {
                if let Some(request_id) = request_id {
                    self.refresh_requests.remove(&request_id);
                    ctx.send_error(
                        Some(request_id),
                        "refresh_cancelled",
                        "error-refresh-cancelled",
                        Some("application scan was cancelled")
                    )?;
                } else {
                    self.startup_pending = false;
                    // Launcher opens during startup share its scan and receive their own acknowledgement.
                    for (request_id, (generation, _)) in self.refresh_requests.drain() {
                        if report.cancelled {
                            ctx.send_error(
                                Some(request_id),
                                "refresh_cancelled",
                                "error-refresh-cancelled",
                                Some("application scan was cancelled")
                            )?;
                        } else {
                            ctx.send(&Message::Refreshed {
                                request_id,
                                generation
                            })?;
                        }
                    }
                }
                if !report.cancelled && (!report.complete || report.warnings > 0) {
                    eprintln!(
                        "application scan was incomplete with {} path errors",
                        report.warnings
                    );
                }
            }
        }
        Ok(())
    }

    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(worker) = self.worker.take() {
            worker.shutdown().map_err(std::io::Error::other)?;
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = RuntimePaths::from_env()?;
    ExtensionRuntime::run(ApplicationExtension::new(paths))
}
