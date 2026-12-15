use std::sync::{Arc, atomic::AtomicBool};
use std::time::Duration;

use nanika_protocol::{
    ExtensionConfiguration, ExtensionStateResponse, HostServiceResponse, Message, ProtocolError,
    SourceRead, ViewEvent
};

use crate::{ExtensionContext, ExtensionError};

/// Managed lifecycle trait implemented by built-in and external Rust extensions.
pub trait ExtensionHandler: Sized {
    /// Custom event type emitted by background workers into the managed runtime loop.
    type Event: Send + 'static;

    /// Validates the initial extension configuration before `Message::Initialized` is sent.
    fn initialize(
        &mut self,
        request_id: &str,
        configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError>;

    /// Invoked immediately after `Message::Initialized` has been sent to the host.
    fn on_initialized(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Handles `Message::Query`. `cancelled` flips to `true` as soon as a matching `Cancel` or
    /// superseding `Query` arrives on stdin.
    fn on_query(
        &mut self,
        request_id: String,
        _generation: u64,
        _query: String,
        _incremental: bool,
        _cancelled: Arc<AtomicBool>,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::Invoke`.
    fn on_invoke(
        &mut self,
        request_id: String,
        _generation: u64,
        _entry_id: String,
        _action_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::ViewEvent`.
    fn on_view_event(
        &mut self,
        request_id: String,
        _generation: u64,
        _view_id: String,
        _revision: u64,
        _event: ViewEvent,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::ViewClose`.
    fn on_view_close(
        &mut self,
        request_id: String,
        _view_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::TextRead`.
    fn on_text_read(
        &mut self,
        request_id: String,
        _generation: u64,
        _view_id: String,
        _read: SourceRead,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::CatalogRead`.
    fn on_catalog_read(
        &mut self,
        request_id: String,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::CatalogApplied`.
    fn on_catalog_applied(
        &mut self,
        _transaction: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            None,
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::Refresh`. Defaults to sending `Message::Refreshed`.
    fn on_refresh(
        &mut self,
        request_id: String,
        generation: u64,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send(&Message::Refreshed {
            request_id,
            generation
        })?;
        Ok(())
    }

    /// Handles `Message::ConfigurationChanged`.
    ///
    /// Extensions apply updated configuration live to active state and open views (emitting
    /// `ViewsChanged` or `IndexUpdated` as needed) without requiring manual refresh or
    /// reconnect. When replacing an underlying worker would interrupt accepted in-flight work,
    /// defer only that worker replacement until the active work settles and avoid dispatching
    /// new turns to stale workers.
    fn on_configuration_changed(
        &mut self,
        request_id: String,
        _configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::Cancel` after the runtime's stdin reader has updated active query flags.
    fn on_cancel(
        &mut self,
        _request_id: String,
        _generation: u64,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Handles `Message::PrepareEntries`.
    fn on_prepare_entries(
        &mut self,
        _generation: u64,
        _entry_ids: Vec<String>,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Handles `Message::HostResponse`.
    fn on_host_response(
        &mut self,
        request_id: String,
        _parent_request_id: String,
        _generation: u64,
        _response: HostServiceResponse,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles `Message::StateResponse`.
    fn on_state_response(
        &mut self,
        request_id: String,
        _response: ExtensionStateResponse,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            Some(request_id),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles an unsolicited `Message::Error` sent by the host.
    fn on_host_error(
        &mut self,
        _request_id: Option<String>,
        _error: ProtocolError,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Err(ExtensionError::fatal(
            "Unexpected host error outside a service response."
        ))
    }

    /// Handles extension-only frames (`Initialized`, `Snapshot`, etc.) if received from the host.
    fn on_unexpected_message(
        &mut self,
        message: Message,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        ctx.send_error(
            message.request_id().map(str::to_owned),
            "unsupported_message",
            "error-unsupported-message",
            None
        )?;
        Ok(())
    }

    /// Handles a background worker event posted through [`crate::EventSender`].
    fn on_event(
        &mut self,
        _event: Self::Event,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Optional wait duration before calling [`Self::on_timeout`].
    fn poll_timeout(&self) -> Option<Duration> {
        None
    }

    /// Called when [`Self::poll_timeout`] elapses without an incoming frame or worker event.
    fn on_timeout(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Hook invoked after each dispatched protocol message or worker event succeeds.
    fn after_dispatch(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        Ok(())
    }

    /// Clean shutdown hook invoked after the event receiver has dropped, preventing worker deadlocks.
    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }
}
