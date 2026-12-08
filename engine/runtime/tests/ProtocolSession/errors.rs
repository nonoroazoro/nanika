use super::{_extension_reported_error, ProtocolSession};
use crate::{
    ExtensionInput, ExtensionLimits, FrameReader, SupervisorError, TransportControl, TransportParts
};
use nanika_localization::{ResourceSet, SupportedLocale};
use nanika_protocol::{
    FrameError, Message, PROTOCOL_NAME, ProtocolError, message, read_frame, write_frame
};
use std::collections::VecDeque;
use std::io::{self, PipeReader, Write};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

#[test]
fn correlated_business_failure_retains_both_locales_and_its_diagnostic_source() {
    let resources = ResourceSet::new(
        SupportedLocale::English,
        [
            (
                SupportedLocale::English,
                vec![("en.ftl".into(), "failed = Try another file".into())]
            ),
            (
                SupportedLocale::SimplifiedChinese,
                vec![("zh.ftl".into(), "failed = 请尝试其他文件".into())]
            )
        ]
        .into(),
        true
    )
    .unwrap();
    let failure = _extension_reported_error(
        "invoke",
        "action",
        Some("action"),
        ProtocolError::new("open_failed", message("failed", [])).with_detail("OS detail"),
        Some(&resources)
    );
    assert!(std::error::Error::source(&failure).is_some());
    let SupervisorError::Reported(error) = failure else {
        panic!("business failure must remain typed");
    };
    assert_eq!(
        error.messages[&SupportedLocale::English],
        "Try another file"
    );
    assert_eq!(
        error.messages[&SupportedLocale::SimplifiedChinese],
        "请尝试其他文件"
    );
    assert_eq!(error.error.detail.as_deref(), Some("OS detail"));
}

#[test]
fn foreign_correlation_and_unbound_references_remain_protocol_failures() {
    for response in [None, Some("other"), Some("action")] {
        let error = _extension_reported_error(
            "invoke",
            "action",
            response,
            ProtocolError::new("open_failed", message("failed", [])),
            None
        );
        assert!(matches!(error, SupervisorError::UnexpectedMessage(_)));
        let detail = error.to_string();
        assert!(detail.contains(if response == Some("action") {
            "requires package localization resources"
        } else {
            "uncorrelated"
        }));
    }
}

struct _MemoryPipe {
    reader: Option<PipeReader>
}

impl FrameReader for _MemoryPipe {
    fn read_frame(&mut self) -> Result<Option<Message>, FrameError> {
        let Some(reader) = self.reader.as_mut() else {
            return Ok(None);
        };
        read_frame(reader)
    }
}

struct _MemoryControl {
    closed: Arc<AtomicBool>,
    wait_block: Option<(Arc<AtomicBool>, mpsc::SyncSender<()>)>
}

impl TransportControl for _MemoryControl {
    fn check_running(&mut self) -> io::Result<Option<String>> {
        if self.closed.load(Ordering::Acquire) {
            Ok(Some("in-memory transport terminated".to_owned()))
        } else {
            Ok(None)
        }
    }

    fn terminate(&mut self) -> io::Result<()> {
        self.closed.store(true, Ordering::Release);
        Ok(())
    }

    fn wait_exit(
        &mut self,
        check_shutdown: &mut dyn FnMut() -> Result<(), SupervisorError>
    ) -> Result<Option<ExitStatus>, SupervisorError> {
        if let Some((hold, entered)) = &self.wait_block {
            let _ = entered.try_send(());
            while hold.load(Ordering::Acquire) {
                check_shutdown()?;
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Ok(None)
    }

    fn stderr_tail(&self) -> String {
        String::new()
    }

    fn join_stderr(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct _SinkWriter;

impl Write for _SinkWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn handshake_and_shutdown_work_over_in_memory_transport() {
    let (mut host_out_rx, host_out_tx) = io::pipe().unwrap();
    let (ext_out_rx, mut ext_out_tx) = io::pipe().unwrap();
    let closed = Arc::new(AtomicBool::new(false));
    let parts = TransportParts {
        input: ExtensionInput::spawn(host_out_tx).unwrap(),
        reader: Box::new(_MemoryPipe {
            reader: Some(ext_out_rx)
        }),
        control: Box::new(_MemoryControl {
            closed: Arc::clone(&closed),
            wait_block: None
        }),
        limits: ExtensionLimits::default()
    };

    let peer = std::thread::spawn(move || {
        match read_frame(&mut host_out_rx).unwrap() {
            Some(Message::Initialize {
                request_id,
                protocol,
                ..
            }) => {
                assert_eq!(protocol, PROTOCOL_NAME);
                write_frame(
                    &mut ext_out_tx,
                    &Message::Initialized {
                        request_id,
                        protocol: PROTOCOL_NAME.to_owned()
                    }
                )
                .unwrap();
            }
            other => panic!("unexpected handshake message: {other:?}")
        }
        assert!(read_frame(&mut host_out_rx).unwrap().is_none());
        drop(ext_out_tx);
    });

    let mut session = ProtocolSession::from_transport(parts, Arc::new(Mutex::new(None))).unwrap();
    session.initialize("init-1").unwrap();
    session.shutdown().unwrap();
    peer.join().unwrap();
}

#[test]
fn reader_overflow_disconnects_without_blocking() {
    struct _FloodReader {
        gate: Option<mpsc::Receiver<()>>,
        frames: VecDeque<Message>
    }

    impl FrameReader for _FloodReader {
        fn read_frame(&mut self) -> Result<Option<Message>, FrameError> {
            if let Some(gate) = self.gate.take() {
                let _ = gate.recv();
            }
            Ok(Some(self.frames.pop_front().unwrap_or_else(|| {
                Message::Result {
                    request_id: "flood".into(),
                    generation: 1,
                    effect: nanika_protocol::NavigationEffect::None
                }
            })))
        }
    }

    let (gate_tx, gate_rx) = mpsc::channel();
    let (exit_tx, exit_rx) = mpsc::channel();
    let (refresh_tx, refresh_rx) = mpsc::channel();
    let mut frames = VecDeque::new();
    for index in 0..8 {
        frames.push_back(Message::Result {
            request_id: format!("flood-{index}"),
            generation: 1,
            effect: nanika_protocol::NavigationEffect::None
        });
    }
    let closed = Arc::new(AtomicBool::new(false));
    let parts = TransportParts {
        input: ExtensionInput::spawn(_SinkWriter).unwrap(),
        reader: Box::new(_FloodReader {
            gate: Some(gate_rx),
            frames
        }),
        control: Box::new(_MemoryControl {
            closed: Arc::clone(&closed),
            wait_block: None
        }),
        limits: ExtensionLimits {
            frame_queue_capacity: 2,
            ..Default::default()
        }
    };

    let mut session = ProtocolSession::from_transport(parts, Arc::new(Mutex::new(None))).unwrap();
    session.observe_exit(Arc::new(move |reason| {
        let _ = exit_tx.send(reason);
    }));
    // Register pending reply before releasing the flood reader so it is deterministically observed.
    assert!(session.replies.register_refresh(
        "refresh-1".into(),
        1,
        None,
        Box::new(move |result| {
            let _ = refresh_tx.send(result);
        })
    ));
    gate_tx.send(()).unwrap();

    let reason = exit_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("reader must disconnect on queue overflow without blocking");
    assert!(reason.contains("overflowed"), "{reason}");
    let reply_err = refresh_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("pending reply should fail on overflow")
        .unwrap_err();
    assert!(reply_err.to_string().contains("overflowed"), "{reply_err}");

    let (late_tx, late_rx) = mpsc::channel();
    assert!(!session.replies.register_refresh(
        "refresh-2".into(),
        2,
        None,
        Box::new(move |result| {
            let _ = late_tx.send(result);
        })
    ));
    let late_err = late_rx.recv().unwrap().unwrap_err();
    assert!(late_err.to_string().contains("overflowed"), "{late_err}");

    let started = Instant::now();
    session.initialized = true;
    let query_err = session.query("q-1", 1, "").unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(query_err.to_string().contains("overflowed"), "{query_err}");
    assert!(closed.load(Ordering::Acquire));
}

#[test]
fn shutdown_interruption_during_wait_exit_terminates_transport() {
    let (_host_out_rx, host_out_tx) = io::pipe().unwrap();
    let (ext_out_rx, ext_out_tx) = io::pipe().unwrap();
    let closed = Arc::new(AtomicBool::new(false));
    let hold = Arc::new(AtomicBool::new(true));
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let parts = TransportParts {
        input: ExtensionInput::spawn(host_out_tx).unwrap(),
        reader: Box::new(_MemoryPipe {
            reader: Some(ext_out_rx)
        }),
        control: Box::new(_MemoryControl {
            closed: Arc::clone(&closed),
            wait_block: Some((Arc::clone(&hold), entered_tx))
        }),
        limits: ExtensionLimits::default()
    };

    let shutdown_signal = Arc::new(AtomicBool::new(false));
    let mut session = ProtocolSession::from_transport(parts, Arc::new(Mutex::new(None))).unwrap();
    session.set_shutdown_signal(Arc::clone(&shutdown_signal));
    // Close peer stdout immediately so shutdown advances to `control.wait_exit`.
    drop(ext_out_tx);

    let trigger = Arc::clone(&shutdown_signal);
    let signaler = std::thread::spawn(move || {
        entered_rx.recv().unwrap();
        trigger.store(true, Ordering::Release);
    });

    let err = session.shutdown().unwrap_err();
    signaler.join().unwrap();
    hold.store(false, Ordering::Release);
    assert!(matches!(
        err,
        SupervisorError::Terminated("application shutdown")
    ));
    assert!(closed.load(Ordering::Acquire));
}
