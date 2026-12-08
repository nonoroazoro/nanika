use std::io::Write;
use std::sync::mpsc;

use nanika_extension_sdk::{
    ExtensionRuntime, HostServiceClient, HostServiceMatch, HostServiceResolution, ProtocolSender
};
use nanika_protocol::{
    HostServiceFailure, HostServiceFailureKind, HostServiceRequest, HostServiceResponse, Message,
    PROTOCOL_NAME, read_frame, write_frame
};

struct _TestHostHandler {
    host: HostServiceClient<&'static str>
}

impl nanika_extension_sdk::ExtensionHandler for _TestHostHandler {
    type Event = ();

    fn initialize(
        &mut self,
        _request_id: &str,
        _configuration: nanika_protocol::ExtensionConfiguration,
        _ctx: &mut nanika_extension_sdk::ExtensionContext<Self::Event>
    ) -> Result<(), nanika_extension_sdk::ExtensionError> {
        Ok(())
    }

    fn on_invoke(
        &mut self,
        request_id: String,
        generation: u64,
        _entry_id: String,
        _action_id: String,
        ctx: &mut nanika_extension_sdk::ExtensionContext<Self::Event>
    ) -> Result<(), nanika_extension_sdk::ExtensionError> {
        self.host.request(
            &ctx.sender(),
            request_id,
            generation,
            HostServiceRequest::SystemAction {
                action: nanika_protocol::SystemAction::Lock
            },
            "ctx"
        )?;
        Ok(())
    }

    fn on_host_response(
        &mut self,
        request_id: String,
        parent_request_id: String,
        generation: u64,
        response: HostServiceResponse,
        ctx: &mut nanika_extension_sdk::ExtensionContext<Self::Event>
    ) -> Result<(), nanika_extension_sdk::ExtensionError> {
        match self
            .host
            .resolve(&request_id, &parent_request_id, generation, response)
        {
            HostServiceResolution::Matched(HostServiceMatch {
                parent_request_id,
                generation,
                response: HostServiceResponse::SystemActionSubmitted,
                context
            }) => {
                assert_eq!(context, "ctx");
                ctx.send(&Message::Result {
                    request_id: parent_request_id,
                    generation,
                    effect: nanika_protocol::NavigationEffect::Dismiss
                })?;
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
            }
            HostServiceResolution::Unknown
            | HostServiceResolution::Mismatched
            | HostServiceResolution::Matched(_) => {}
        }
        Ok(())
    }
}

#[test]
fn host_service_client_rejects_mismatched_and_settles_exact_response() {
    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();

    let pipe_in = _ChannelReader {
        rx: in_rx,
        buf: Vec::new(),
        pos: 0
    };
    let pipe_out = _ChannelWriter { tx: out_tx };

    let handle = std::thread::spawn(move || {
        ExtensionRuntime::run_with_io(
            pipe_in,
            pipe_out,
            _TestHostHandler {
                host: HostServiceClient::new()
            }
        )
        .unwrap();
    });

    let send = |msg: &Message| {
        let mut frame = Vec::new();
        write_frame(&mut frame, msg).unwrap();
        in_tx.send(frame).unwrap();
    };
    let mut recv_buf = Vec::new();
    let mut recv = || loop {
        if let Some(msg) = read_frame(&mut &recv_buf[..]).unwrap() {
            let mut cursor = std::io::Cursor::new(&recv_buf);
            let parsed = read_frame(&mut cursor).unwrap().unwrap();
            let consumed = cursor.position() as usize;
            recv_buf.drain(..consumed);
            let _ = msg;
            return parsed;
        }
        recv_buf.extend_from_slice(&out_rx.recv().unwrap());
    };

    send(&Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: Default::default()
    });
    assert!(matches!(recv(), Message::Initialized { .. }));

    send(&Message::Invoke {
        request_id: "inv-1".into(),
        generation: 7,
        entry_id: "lock".into(),
        action_id: "exec".into()
    });
    let Message::HostRequest {
        request_id: svc_id,
        parent_request_id,
        generation,
        ..
    } = recv()
    else {
        panic!("expected host request");
    };
    assert_eq!(parent_request_id, "inv-1");
    assert_eq!(generation, 7);

    // Stale/mismatched response must leave the request pending.
    send(&Message::HostResponse {
        request_id: svc_id.clone(),
        parent_request_id: "other".into(),
        generation,
        response: HostServiceResponse::Failed {
            failure: HostServiceFailure::new(HostServiceFailureKind::Failed, "stale")
        }
    });
    send(&Message::HostResponse {
        request_id: svc_id.clone(),
        parent_request_id: parent_request_id.clone(),
        generation: generation + 1,
        response: HostServiceResponse::SystemActionSubmitted
    });

    // Send a concurrent Refresh while HostRequest is pending to verify non-blocking handling.
    send(&Message::Refresh {
        request_id: "refresh-1".into(),
        generation: 7
    });
    assert!(matches!(
        recv(),
        Message::Refreshed { request_id, generation: 7 } if request_id == "refresh-1"
    ));

    // Exact HostResponse settles the pending invocation.
    send(&Message::HostResponse {
        request_id: svc_id,
        parent_request_id,
        generation,
        response: HostServiceResponse::SystemActionSubmitted
    });
    assert!(matches!(
        recv(),
        Message::Result { request_id, generation: 7, .. } if request_id == "inv-1"
    ));

    drop(in_tx);
    handle.join().unwrap();
    let _ = std::mem::size_of::<ProtocolSender>();
}

struct _ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize
}

impl std::io::Read for _ChannelReader {
    fn read(&mut self, dst: &mut [u8]) -> std::io::Result<usize> {
        while self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0)
            }
        }
        let n = dst.len().min(self.buf.len() - self.pos);
        dst[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

struct _ChannelWriter {
    tx: mpsc::Sender<Vec<u8>>
}

impl Write for _ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.tx
            .send(buf.to_vec())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
