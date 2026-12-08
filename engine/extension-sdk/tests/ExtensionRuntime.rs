use std::io::Write;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc
};

use nanika_extension_sdk::{
    ExtensionContext, ExtensionError, ExtensionHandler, ExtensionRuntime, event_channel
};
use nanika_protocol::{ExtensionConfiguration, Message, PROTOCOL_NAME, read_frame, write_frame};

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

struct _RuntimeProbeHandler {
    seen_cancelled: Arc<AtomicBool>,
    worker_joined: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>
}

impl ExtensionHandler for _RuntimeProbeHandler {
    type Event = u32;

    fn initialize(
        &mut self,
        _request_id: &str,
        _configuration: ExtensionConfiguration,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        let sender = ctx.event_sender();
        // Saturate a separate worker send loop to verify shutdown drops receiver before joining.
        self.worker = Some(std::thread::spawn(move || {
            for i in 0..10_000 {
                if sender.send(i).is_err() {
                    break;
                }
            }
        }));
        Ok(())
    }

    fn on_query(
        &mut self,
        request_id: String,
        generation: u64,
        _query: String,
        _incremental: bool,
        cancelled: Arc<AtomicBool>,
        ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), ExtensionError> {
        for _ in 0..500 {
            if cancelled.load(Ordering::Acquire) {
                self.seen_cancelled.store(true, Ordering::Release);
                return Err(ExtensionError::protocol(
                    "cancelled",
                    "error-cancelled",
                    None
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        ctx.send(&Message::Snapshot {
            request_id,
            generation,
            complete: true,
            replace: true,
            removed: Vec::new(),
            entries: Vec::new()
        })?;
        Ok(())
    }

    fn shutdown(
        &mut self,
        _ctx: &mut ExtensionContext<Self::Event>
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(handle) = self.worker.take() {
            handle.join().unwrap();
            self.worker_joined.store(true, Ordering::Release);
        }
        Ok(())
    }
}

#[test]
fn enforces_handshake_cancels_queries_and_unblocks_shutdown_workers() {
    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let seen_cancelled = Arc::new(AtomicBool::new(false));
    let worker_joined = Arc::new(AtomicBool::new(false));

    let seen_clone = Arc::clone(&seen_cancelled);
    let joined_clone = Arc::clone(&worker_joined);

    let handle = std::thread::spawn(move || {
        ExtensionRuntime::run_with_io(
            _ChannelReader {
                rx: in_rx,
                buf: Vec::new(),
                pos: 0
            },
            _ChannelWriter { tx: out_tx },
            _RuntimeProbeHandler {
                seen_cancelled: seen_clone,
                worker_joined: joined_clone,
                worker: None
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
        if !recv_buf.is_empty() {
            let mut cursor = std::io::Cursor::new(&recv_buf);
            if let Ok(Some(parsed)) = read_frame(&mut cursor) {
                let consumed = cursor.position() as usize;
                recv_buf.drain(..consumed);
                return parsed;
            }
        }
        recv_buf.extend_from_slice(&out_rx.recv().unwrap());
    };

    // Pre-init request rejected with not_initialized.
    send(&Message::Refresh {
        request_id: "early".into(),
        generation: 1
    });
    assert!(matches!(
        recv(),
        Message::Error { request_id: Some(id), error } if id == "early" && error.code == "not_initialized"
    ));

    // Wrong protocol rejected.
    send(&Message::Initialize {
        request_id: "bad-proto".into(),
        protocol: "wrong/0".into(),
        configuration: Default::default()
    });
    assert!(matches!(
        recv(),
        Message::Error { request_id: Some(id), error } if id == "bad-proto" && error.code == "unsupported_protocol"
    ));

    // Valid Initialize succeeds; duplicate rejected.
    send(&Message::Initialize {
        request_id: "init-1".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: Default::default()
    });
    assert!(matches!(
        recv(),
        Message::Initialized { request_id, .. } if request_id == "init-1"
    ));
    send(&Message::Initialize {
        request_id: "init-2".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration: Default::default()
    });
    assert!(matches!(
        recv(),
        Message::Error { request_id: Some(id), error } if id == "init-2" && error.code == "already_initialized"
    ));

    // Start query then immediately cancel it via Cancel frame.
    send(&Message::Query {
        request_id: "q1".into(),
        generation: 1,
        query: "slow".into(),
        incremental: false
    });
    send(&Message::Cancel {
        request_id: "q1".into(),
        generation: 1
    });
    assert!(matches!(
        recv(),
        Message::Error { request_id: Some(id), error } if id == "q1" && error.code == "cancelled"
    ));
    assert!(seen_cancelled.load(Ordering::Acquire));

    drop(in_tx);
    handle.join().unwrap();
    assert!(worker_joined.load(Ordering::Acquire));
}

#[test]
fn event_channel_filters_extension_events_for_standalone_tests() {
    let (tx, rx) = event_channel::<&'static str>(2);
    tx.send("hello").unwrap();
    assert_eq!(rx.recv().unwrap(), "hello");
}
