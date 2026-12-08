use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use nanika_extension_script::{RUN_ACTION_ID, ScriptConfig, ScriptEntry};
use nanika_extension_sdk::{
    CatalogChannel, ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime,
    HostServiceClient, HostServiceMatch, HostServiceResolution
};
use nanika_protocol::{
    ExtensionConfiguration, HostServiceRequest, HostServiceResponse, Message, NavigationEffect
};

#[path = "ScriptDiscovery.rs"]
mod script_discovery;
#[path = "ScriptEvent.rs"]
mod script_event;
#[path = "ScriptScan.rs"]
mod script_scan;

use script_discovery::ScriptDiscovery;
use script_event::ScriptEvent;
use script_scan::ScriptScan;

struct ScriptExtension {
    config: Option<ScriptConfig>,
    scripts: Arc<RwLock<BTreeMap<String, ScriptEntry>>>,
    discovery: Option<ScriptDiscovery>,
    scan_generation: u64,
    startup_pending: bool,
    catalog: CatalogChannel,
    refreshes: HashMap<String, (u64, u64)>,
    configurations: HashMap<String, ScriptConfig>,
    host: HostServiceClient<()>
}

impl ScriptExtension {
    fn new() -> Self {
        Self {
            config: None,
            scripts: Arc::new(RwLock::new(BTreeMap::new())),
            discovery: None,
            scan_generation: 1,
            startup_pending: true,
            catalog: CatalogChannel::new(),
            refreshes: HashMap::new(),
            configurations: HashMap::new(),
            host: HostServiceClient::new()
        }
    }

    fn discovery(&self) -> &ScriptDiscovery {
        self.discovery
            .as_ref()
            .expect("script discovery initialized")
    }
}

impl ExtensionHandler for ScriptExtension {
    type Event = ScriptEvent;

    fn initialize(
        &mut self,
        _request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let config = ScriptConfig::from_configuration(&configuration).map_err(|detail| {
            ExtensionError::protocol(
                "invalid_configuration",
                "error-invalid-configuration",
                Some(&detail)
            )
        })?;
        let discovery = ScriptDiscovery::spawn(ctx.event_sender(), Arc::clone(&self.scripts))?;
        discovery
            .scan(ScriptScan {
                request_id: None,
                generation: self.scan_generation,
                config: config.clone(),
                configuration: false
            })
            .map_err(ExtensionError::fatal)?;
        self.config = Some(config);
        self.discovery = Some(discovery);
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

    fn on_invoke(
        &mut self,
        request_id: String,
        generation: u64,
        entry_id: String,
        action_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let descriptor = self
            .scripts
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(&entry_id)
            .filter(|_| action_id == RUN_ACTION_ID)
            .ok_or_else(|| "script entry or action does not exist".to_owned())
            .and_then(|script| script.launch_descriptor())
            .map_err(|detail| {
                ExtensionError::protocol(
                    "script_unavailable",
                    "error-script-unavailable",
                    Some(&detail)
                )
            })?;
        self.host.request(
            &ctx.sender(),
            request_id,
            generation,
            HostServiceRequest::Launch { descriptor },
            ()
        )?;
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
                        Some("host response does not match the pending script invocation")
                    )?;
                }
                Ok(())
            }
            HostServiceResolution::Matched(HostServiceMatch {
                parent_request_id,
                generation,
                response: HostServiceResponse::Launched,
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
                    Some("host response does not match the pending script invocation")
                )?;
                Ok(())
            }
        }
    }

    fn on_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if self.startup_pending {
            self.refreshes.insert(request_id, (generation, 1));
        } else {
            self.scan_generation += 1;
            let scan_gen = self.scan_generation;
            let config = self
                .config
                .as_ref()
                .expect("script configuration initialized")
                .clone();
            self.discovery()
                .scan(ScriptScan {
                    request_id: Some(request_id.clone()),
                    generation: scan_gen,
                    config,
                    configuration: false
                })
                .map_err(ExtensionError::fatal)?;
            self.refreshes.insert(request_id, (generation, scan_gen));
        }
        Ok(())
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        configuration: ExtensionConfiguration,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let updated = ScriptConfig::from_configuration(&configuration).map_err(|detail| {
            ExtensionError::protocol(
                "invalid_configuration",
                "error-invalid-configuration",
                Some(&detail)
            )
        })?;
        self.scan_generation += 1;
        let scan_gen = self.scan_generation;
        self.discovery()
            .scan(ScriptScan {
                request_id: Some(request_id.clone()),
                generation: scan_gen,
                config: updated.clone(),
                configuration: true
            })
            .map_err(ExtensionError::fatal)?;
        self.configurations.insert(request_id, updated);
        Ok(())
    }

    fn on_cancel(
        &mut self,
        request_id: String,
        generation: u64,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        if let Some((expected, scan)) = self.refreshes.get(&request_id)
            && *expected == generation
        {
            self.discovery().cancel(*scan);
        }
        Ok(())
    }

    fn on_event(
        &mut self,
        event: Self::Event,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        match event {
            ScriptEvent::CatalogUpdated { entry_ids } => {
                let current = self
                    .scripts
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
            ScriptEvent::ScanFinished { request_id, result } => {
                if let Some(id) = request_id {
                    if let Some(updated) = self.configurations.remove(&id) {
                        match result {
                            Ok(()) => {
                                self.config = Some(updated);
                                ctx.send(&Message::ConfigurationApplied { request_id: id })?;
                            }
                            Err(detail) => {
                                ctx.send_error(
                                    Some(id),
                                    "configuration_apply_failed",
                                    "error-apply-configuration",
                                    Some(&detail)
                                )?;
                            }
                        }
                    } else if let Some((generation, _)) = self.refreshes.remove(&id) {
                        _send_refresh_result(ctx, id, generation, &result)?;
                    }
                } else {
                    self.startup_pending = false;
                    if let Err(message) = &result {
                        eprintln!("script startup scan failed: {message}");
                    }
                    for (id, (generation, _)) in self.refreshes.drain() {
                        _send_refresh_result(ctx, id, generation, &result)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.discovery.take();
        Ok(())
    }
}

fn _send_refresh_result(
    ctx: &ExtensionContext<ScriptEvent>,
    request_id: String,
    generation: u64,
    result: &Result<(), String>
) -> Result<(), ExtensionError> {
    match result {
        Ok(()) => ctx.send(&Message::Refreshed {
            request_id,
            generation
        })?,
        Err(detail) => ctx.send_error(
            Some(request_id),
            "discovery_failed",
            "error-discovery",
            Some(detail)
        )?
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ExtensionRuntime::run(ScriptExtension::new())
}
