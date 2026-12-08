use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering}
};

use nanika_extension_calculator::{COPY_ACTION_ID, CalculatorEngine};
use nanika_extension_sdk::{
    ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime, HostServiceClient,
    HostServiceMatch, HostServiceResolution
};
use nanika_protocol::{
    ClipboardContent, ExtensionConfiguration, HostServiceRequest, HostServiceResponse, Message,
    NavigationEffect
};

struct CalculatorExtension {
    engine: CalculatorEngine,
    results: HashMap<String, String>,
    host: HostServiceClient<()>
}

impl ExtensionHandler for CalculatorExtension {
    type Event = ();

    fn initialize(
        &mut self,
        _request_id: &str,
        _configuration: ExtensionConfiguration,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    fn on_query(
        &mut self,
        request_id: String,
        generation: u64,
        query: String,
        _incremental: bool,
        cancelled: Arc<AtomicBool>,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        self.results.clear();
        let entries = self
            .engine
            .evaluate_cancellable(&query, &cancelled)
            .map(|(candidate, result)| {
                self.results.insert(candidate.entry_id.clone(), result);
                vec![candidate]
            })
            .unwrap_or_default();
        if cancelled.load(Ordering::Acquire) {
            return Err(ExtensionError::protocol(
                "cancelled",
                "error-cancelled",
                None
            ));
        }
        ctx.send(&Message::Snapshot {
            replace: true,
            removed: Vec::new(),
            request_id,
            generation,
            complete: true,
            entries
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
        let Some(value) = self
            .results
            .get(&entry_id)
            .filter(|_| action_id == COPY_ACTION_ID)
            .cloned()
        else {
            return Err(ExtensionError::protocol(
                "unknown_action",
                "error-unknown-action",
                None
            ));
        };
        self.host.request(
            &ctx.sender(),
            request_id,
            generation,
            HostServiceRequest::WriteClipboard {
                content: ClipboardContent::Text { value }
            },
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
        let HostServiceMatch {
            parent_request_id,
            generation,
            response,
            ..
        } = match self
            .host
            .resolve(&request_id, &parent_request_id, generation, response)
        {
            HostServiceResolution::Matched(matched) => matched,
            HostServiceResolution::Mismatched | HostServiceResolution::Unknown => {
                return Ok(());
            }
        };
        let reply = match response {
            HostServiceResponse::ClipboardWritten { .. } => Message::Result {
                request_id: parent_request_id,
                generation,
                effect: NavigationEffect::Dismiss
            },
            HostServiceResponse::Failed { failure } => Message::Error {
                request_id: Some(parent_request_id),
                error: failure.into_error("error-host-service")
            },
            _ => {
                ctx.send_error(
                    Some(parent_request_id),
                    "invalid_host_response",
                    "error-invalid-response",
                    Some("unexpected host service response for calculator")
                )?;
                return Ok(());
            }
        };
        ctx.send(&reply)?;
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ExtensionRuntime::run(CalculatorExtension {
        engine: CalculatorEngine::new(),
        results: HashMap::new(),
        host: HostServiceClient::new()
    })
}
