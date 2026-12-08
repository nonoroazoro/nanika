//! A read-only external extension. Its runtime depends only on the wire protocol and SDK.
use nanika_extension_sdk::{ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime};
use nanika_protocol::{
    ExtensionConfiguration, Message, NavigationEffect, VIEW_OPEN_ACTION_ID, ViewEvent
};

mod view;

struct LocalizedExample;

impl ExtensionHandler for LocalizedExample {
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
        if entry_id == "example.files" && action_id == VIEW_OPEN_ACTION_ID {
            ctx.send(&Message::Result {
                request_id,
                generation,
                effect: NavigationEffect::Push {
                    view_id: "example.files".into(),
                    revision: 1,
                    view: Box::new(view::files())
                }
            })?;
            return Ok(());
        }
        Err(ExtensionError::fatal(
            "Unexpected request for the read-only example"
        ))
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
        if view_id == "example.files"
            && revision == 1
            && matches!(event, ViewEvent::Resumed | ViewEvent::Invalidated)
        {
            ctx.send(&Message::ViewUpdated {
                request_id,
                generation,
                view_id,
                revision,
                effect: NavigationEffect::None,
                view: None
            })?;
            return Ok(());
        }
        Err(ExtensionError::fatal(
            "Unexpected request for the read-only example"
        ))
    }

    fn on_view_close(
        &mut self,
        request_id: String,
        view_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send(&Message::ViewClosed {
            request_id,
            view_id
        })?;
        Ok(())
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

    fn on_host_error(
        &mut self,
        _request_id: Option<String>,
        _error: nanika_protocol::ProtocolError,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Err(ExtensionError::fatal(
            "Unexpected request for the read-only example"
        ))
    }

    fn on_unexpected_message(
        &mut self,
        _message: Message,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Err(ExtensionError::fatal(
            "Unexpected request for the read-only example"
        ))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ExtensionRuntime::run(LocalizedExample)
}
