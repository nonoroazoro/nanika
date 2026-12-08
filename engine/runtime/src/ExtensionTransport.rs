use std::io;
use std::process::ExitStatus;

use nanika_protocol::{FrameError, Message};

use crate::{ExtensionInput, ExtensionLimits, SupervisorError};

/// Stream of decoded protocol frames arriving from an extension transport.
pub(crate) trait FrameReader: Send {
    fn read_frame(&mut self) -> Result<Option<Message>, FrameError>;
}

/// Lifecycle control for the transport backing a [`crate::ProtocolSession`].
pub(crate) trait TransportControl: Send {
    /// Returns a human-readable diagnostic if the transport has already exited unexpectedly.
    fn check_running(&mut self) -> io::Result<Option<String>>;
    fn terminate(&mut self) -> io::Result<()>;
    /// Waits for clean exit and process-tree drainage after stdout EOF without joining stderr yet.
    fn wait_exit(
        &mut self,
        check_shutdown: &mut dyn FnMut() -> Result<(), SupervisorError>
    ) -> Result<Option<ExitStatus>, SupervisorError>;
    fn stderr_tail(&self) -> String;
    fn join_stderr(&mut self) -> io::Result<()>;
}

/// Transport endpoints assembled for a [`crate::ProtocolSession`].
pub(crate) struct TransportParts {
    pub(crate) input: ExtensionInput,
    pub(crate) reader: Box<dyn FrameReader>,
    pub(crate) control: Box<dyn TransportControl>,
    pub(crate) limits: ExtensionLimits
}
