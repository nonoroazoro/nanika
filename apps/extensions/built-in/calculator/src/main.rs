use std::collections::HashMap;
use std::io::{BufWriter, stdout};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
mod input;
#[path = "ProtocolInput.rs"]
mod protocol_input;
use protocol_input::ProtocolInput;

use nanika_extension_calculator::{COPY_ACTION_ID, CalculatorEngine};
use nanika_protocol::{
    ClipboardContent, HostServiceRequest, HostServiceResponse, Message, PROTOCOL_NAME, write_frame
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = input::spawn()?;
    let mut output = BufWriter::new(stdout().lock());
    let mut initialized = false;
    let engine = CalculatorEngine::new();
    let mut results = HashMap::<String, String>::new();
    while let Ok(received) = input.recv() {
        let ProtocolInput { message, cancelled } = received?;
        match message {
            Message::Initialize {
                request_id,
                protocol,
                ..
            } if protocol == PROTOCOL_NAME => {
                initialized = true;
                write_frame(
                    &mut output,
                    &Message::Initialized {
                        request_id,
                        protocol: PROTOCOL_NAME.to_owned()
                    }
                )?;
            }
            Message::Initialize { request_id, .. } => _write_error(
                &mut output,
                Some(request_id),
                "unsupported_protocol",
                "error-unsupported-protocol"
            )?,
            message if !initialized => _write_error(
                &mut output,
                request_id(&message),
                "not_initialized",
                "error-not-initialized"
            )?,
            Message::Query {
                request_id,
                generation,
                query,
                ..
            } => {
                results.clear();
                let entries = engine
                    .evaluate_cancellable(&query, &cancelled)
                    .map(|(candidate, result)| {
                        results.insert(candidate.entry_id.clone(), result);
                        vec![candidate]
                    })
                    .unwrap_or_default();
                if cancelled.load(Ordering::Acquire) {
                    _write_error(
                        &mut output,
                        Some(request_id),
                        "cancelled",
                        "error-cancelled"
                    )?;
                    continue;
                }
                write_frame(
                    &mut output,
                    &Message::Snapshot {
                        replace: true,
                        removed: Vec::new(),
                        request_id,
                        generation,
                        complete: true,
                        entries
                    }
                )?;
            }
            Message::Invoke {
                request_id,
                generation,
                entry_id,
                action_id
            } => match results
                .get(&entry_id)
                .filter(|_| action_id == COPY_ACTION_ID)
                .cloned()
            {
                Some(value) => invoke_host(&mut input, &mut output, request_id, generation, value)?,
                None => _write_error(
                    &mut output,
                    Some(request_id),
                    "unknown_action",
                    "error-unknown-action"
                )?
            },
            Message::Refresh {
                request_id,
                generation
            } => write_frame(
                &mut output,
                &Message::Refreshed {
                    request_id,
                    generation
                }
            )?,
            Message::Cancel { .. } => {}
            Message::PrepareEntries { .. } => {}
            message => _write_error(
                &mut output,
                request_id(&message),
                "unsupported_message",
                "error-unsupported-message"
            )?
        }
    }
    Ok(())
}

fn invoke_host(
    input: &mut Receiver<Result<ProtocolInput, nanika_protocol::FrameError>>,
    output: &mut impl std::io::Write,
    request_id: String,
    generation: u64,
    value: String
) -> Result<(), nanika_protocol::FrameError> {
    let service_request_id = format!("host-{request_id}");
    write_frame(
        output,
        &Message::HostRequest {
            request_id: service_request_id.clone(),
            parent_request_id: request_id.clone(),
            generation,
            request: HostServiceRequest::WriteClipboard {
                content: ClipboardContent::Text { value }
            }
        }
    )?;
    loop {
        match input.recv().ok().transpose()?.map(|input| input.message) {
            Some(Message::HostResponse {
                request_id: response_id,
                parent_request_id,
                generation: response_generation,
                response
            }) if response_id == service_request_id
                && parent_request_id == request_id
                && response_generation == generation =>
            {
                let reply = match response {
                    HostServiceResponse::ClipboardWritten { .. } => Message::Result {
                        request_id,
                        generation,
                        effect: nanika_protocol::NavigationEffect::Dismiss
                    },
                    HostServiceResponse::Failed { failure } => Message::Error {
                        request_id: Some(request_id),
                        error: failure.into_error("error-host-service")
                    },
                    _ => continue
                };
                return write_frame(output, &reply);
            }
            Some(Message::Error { .. }) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Unexpected host error outside a service response."
                )
                .into());
            }
            Some(_) => {}
            None => return Ok(())
        }
    }
}

fn _write_error(
    output: &mut impl std::io::Write,
    request_id: Option<String>,
    code: &str,
    reference: &str
) -> Result<(), nanika_protocol::FrameError> {
    write_frame(
        output,
        &Message::Error {
            request_id,
            error: nanika_protocol::ProtocolError::new(
                code,
                nanika_protocol::message(reference, [])
            )
        }
    )
}

fn request_id(message: &Message) -> Option<String> {
    match message {
        Message::Initialize { request_id, .. }
        | Message::Initialized { request_id, .. }
        | Message::CatalogRead { request_id }
        | Message::CatalogBatch { request_id, .. }
        | Message::Query { request_id, .. }
        | Message::Snapshot { request_id, .. }
        | Message::Invoke { request_id, .. }
        | Message::Result { request_id, .. }
        | Message::ViewEvent { request_id, .. }
        | Message::ViewUpdated { request_id, .. }
        | Message::ViewClose { request_id, .. }
        | Message::ViewClosed { request_id, .. }
        | Message::TextRead { request_id, .. }
        | Message::TextReadResult { request_id, .. }
        | Message::Cancel { request_id, .. }
        | Message::Refresh { request_id, .. }
        | Message::Refreshed { request_id, .. }
        | Message::ConfigurationChanged { request_id, .. }
        | Message::ConfigurationProgress { request_id, .. }
        | Message::ConfigurationApplied { request_id }
        | Message::HostRequest { request_id, .. }
        | Message::HostResponse { request_id, .. }
        | Message::StateRequest { request_id, .. }
        | Message::StateResponse { request_id, .. } => Some(request_id.clone()),
        Message::Error { request_id, .. } => request_id.clone(),
        Message::CatalogApplied { .. }
        | Message::CandidatesChanged
        | Message::ViewsChanged { .. }
        | Message::BackgroundWorkChanged { .. }
        | Message::PrepareEntries { .. } => None
    }
}
