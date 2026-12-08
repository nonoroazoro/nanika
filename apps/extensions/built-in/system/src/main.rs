use nanika_extension_sdk::{
    ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime, HostServiceClient,
    HostServiceMatch, HostServiceResolution
};
use nanika_protocol::{
    COMMAND_EXECUTE_ACTION_ID, ExtensionConfiguration, HostServiceRequest, HostServiceResponse,
    Message, NavigationEffect
};

struct SystemExtension {
    host: HostServiceClient<()>
}

impl ExtensionHandler for SystemExtension {
    type Event = ();

    fn initialize(
        &mut self,
        _request_id: &str,
        _configuration: ExtensionConfiguration,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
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
        if self.host.has_pending() {
            return Err(ExtensionError::protocol("busy", "error-busy", None));
        }
        let Some(action) = nanika_extension_system::action_for_entry(&entry_id)
            .filter(|_| action_id == COMMAND_EXECUTE_ACTION_ID)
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
            HostServiceRequest::SystemAction { action },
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
            HostServiceResolution::Unknown => {
                Err(ExtensionError::fatal("Unexpected system service response."))
            }
            HostServiceResolution::Mismatched => Err(ExtensionError::fatal(
                "System service response authority does not match the pending action."
            )),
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
                parent_request_id,
                generation,
                response: HostServiceResponse::SystemActionSubmitted,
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
                parent_request_id, ..
            }) => {
                ctx.send_error(
                    Some(parent_request_id),
                    "invalid_response",
                    "error-invalid-response",
                    None
                )?;
                Ok(())
            }
        }
    }

    fn on_configuration_changed(
        &mut self,
        request_id: String,
        _configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send(&Message::ConfigurationApplied { request_id })?;
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ExtensionRuntime::run(SystemExtension {
        host: HostServiceClient::new()
    })
}
