use std::io::Write;
use std::sync::mpsc;

use nanika_extension_sdk::{ExtensionRuntime, RuntimePaths};
use nanika_protocol::{
    ExtensionConfiguration, HostServiceRequest, HostServiceResponse, Message, NavigationEffect,
    PROTOCOL_NAME, SourceRead, TextRead, VIEW_OPEN_ACTION_ID, View, ViewEvent, read_frame,
    write_frame
};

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

#[test]
fn handles_concurrent_refresh_and_text_read_while_clipboard_copy_is_in_flight() {
    let root = std::env::temp_dir().join(format!("nanika-clipboard-main-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data_root = root.join("data");
    let cache_root = root.join("cache");
    std::fs::create_dir_all(&data_root).unwrap();
    std::fs::create_dir_all(&cache_root).unwrap();

    let payload_root = data_root.join("payloads");
    std::fs::create_dir_all(&payload_root).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let database =
        crate::ClipboardDatabase::open(data_root.join("clipboard.db"), &payload_root).unwrap();
    database
        .upsert(&crate::ClipboardEntry {
            entry_id: "item-1".into(),
            content: nanika_protocol::ClipboardContent::Text {
                value: "copied text".into()
            },
            image_dimensions: None,
            byte_size: 11,
            captured_at: now
        })
        .unwrap();
    drop(database);

    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let paths = RuntimePaths {
        data_root: data_root.clone(),
        cache_root: cache_root.clone()
    };
    let handle = std::thread::spawn(move || {
        ExtensionRuntime::run_with_io(
            _ChannelReader {
                rx: in_rx,
                buf: Vec::new(),
                pos: 0
            },
            _ChannelWriter { tx: out_tx },
            super::ClipboardExtension::new_hermetic(paths)
        )
        .unwrap();
    });

    let send = |msg: &Message| {
        let mut frame = Vec::new();
        write_frame(&mut frame, msg).unwrap();
        in_tx.send(frame).unwrap();
    };
    let mut recv_buf = Vec::new();
    let mut recv_non_invalidation = || loop {
        if !recv_buf.is_empty() {
            let mut cursor = std::io::Cursor::new(&recv_buf);
            if let Ok(Some(parsed)) = read_frame(&mut cursor) {
                let consumed = cursor.position() as usize;
                recv_buf.drain(..consumed);
                match parsed {
                    Message::ViewsChanged { .. } => continue,
                    other => return other
                }
            }
        }
        recv_buf.extend_from_slice(&out_rx.recv().unwrap());
    };

    let configuration = ExtensionConfiguration::new(std::collections::BTreeMap::from([
        (
            "clipboard.maxAgeDays".to_owned(),
            serde_json::json!({"unlimited": false, "value": 7})
        ),
        (
            "clipboard.syntaxHighlighting".to_owned(),
            serde_json::json!(true)
        ),
        (
            "clipboard.maxEntries".to_owned(),
            serde_json::json!({"unlimited": false, "value": 50})
        )
    ]));
    send(&Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::Initialized { .. }
    ));

    send(&Message::Invoke {
        request_id: "open".into(),
        generation: 1,
        entry_id: crate::VIEW_ID.into(),
        action_id: VIEW_OPEN_ACTION_ID.into()
    });
    let Message::Result {
        effect:
            NavigationEffect::Push {
                view_id,
                revision,
                view
            },
        ..
    } = recv_non_invalidation()
    else {
        panic!("expected pushed clipboard view");
    };
    let View::List { list } = *view else {
        panic!("expected list view");
    };
    assert_eq!(list.sections[0].items.len(), 1);
    let item_id = list.sections[0].items[0].id.clone();
    let Some(nanika_protocol::DetailContent::Text { document, .. }) =
        list.detail.as_ref().map(|d| &d.content)
    else {
        panic!("expected text detail document");
    };
    let doc_id = document.id.clone();
    let doc_rev = document.revision.clone();

    // Start copy action; extension emits HostRequest and does NOT block stdin.
    send(&Message::ViewEvent {
        request_id: "copy-1".into(),
        generation: 1,
        view_id: view_id.clone(),
        revision,
        event: ViewEvent::ActionInvoked {
            item_id: Some(item_id),
            action_id: crate::COPY_ACTION_ID.into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    });
    let Message::HostRequest {
        request_id: service_id,
        parent_request_id,
        generation,
        request: HostServiceRequest::WriteClipboard { .. }
    } = recv_non_invalidation()
    else {
        panic!("expected WriteClipboard host request");
    };

    // Concurrent Refresh + TextRead arrive BEFORE HostResponse and must be processed immediately.
    send(&Message::Refresh {
        request_id: "ref-1".into(),
        generation: 2
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::Refreshed { request_id, generation: 2 } if request_id == "ref-1"
    ));

    send(&Message::TextRead {
        request_id: "txt-1".into(),
        generation: 2,
        view_id,
        read: SourceRead::Text(TextRead {
            document_id: doc_id,
            revision: doc_rev,
            index: 0
        })
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::TextReadResult { request_id, .. } if request_id == "txt-1"
    ));

    // Delayed HostResponse settles the copy with Dismiss.
    send(&Message::HostResponse {
        request_id: service_id,
        parent_request_id,
        generation,
        response: HostServiceResponse::ClipboardWritten { revision: 99 }
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::ViewUpdated {
            request_id,
            effect: NavigationEffect::Dismiss,
            ..
        } if request_id == "copy-1"
    ));

    drop(in_tx);
    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn png_copy_lease_protects_payload_until_host_settlement_and_ignores_mismatched_response() {
    let root = std::env::temp_dir().join(format!("nanika-clipboard-png-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data_root = root.join("data");
    let cache_root = root.join("cache");
    let payload_root = data_root.join("payloads");
    std::fs::create_dir_all(&payload_root).unwrap();
    std::fs::create_dir_all(&cache_root).unwrap();

    let entry_id = format!("{:064x}", 1u8);
    let png_path = payload_root.join(format!("{entry_id}.png"));
    std::fs::write(&png_path, [0x89, b'P', b'N', b'G']).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let database =
        crate::ClipboardDatabase::open(data_root.join("clipboard.db"), &payload_root).unwrap();
    database
        .upsert(&crate::ClipboardEntry {
            entry_id: entry_id.clone(),
            content: nanika_protocol::ClipboardContent::PngFile {
                path: png_path.to_string_lossy().into_owned()
            },
            image_dimensions: Some(crate::ClipboardImageDimensions {
                width: 2,
                height: 2
            }),
            byte_size: 4,
            captured_at: now
        })
        .unwrap();
    drop(database);

    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let paths = RuntimePaths {
        data_root: data_root.clone(),
        cache_root
    };
    let handle = std::thread::spawn(move || {
        ExtensionRuntime::run_with_io(
            _ChannelReader {
                rx: in_rx,
                buf: Vec::new(),
                pos: 0
            },
            _ChannelWriter { tx: out_tx },
            super::ClipboardExtension::new_hermetic(paths)
        )
        .unwrap();
    });

    let send = |msg: &Message| {
        let mut frame = Vec::new();
        write_frame(&mut frame, msg).unwrap();
        in_tx.send(frame).unwrap();
    };
    let mut recv_buf = Vec::new();
    let mut recv_non_invalidation = || loop {
        if !recv_buf.is_empty() {
            let mut cursor = std::io::Cursor::new(&recv_buf);
            if let Ok(Some(parsed)) = read_frame(&mut cursor) {
                let consumed = cursor.position() as usize;
                recv_buf.drain(..consumed);
                match parsed {
                    Message::ViewsChanged { .. } => continue,
                    other => return other
                }
            }
        }
        recv_buf.extend_from_slice(&out_rx.recv().unwrap());
    };

    let configuration = ExtensionConfiguration::new(std::collections::BTreeMap::from([
        (
            "clipboard.maxAgeDays".to_owned(),
            serde_json::json!({"unlimited": false, "value": 7})
        ),
        (
            "clipboard.syntaxHighlighting".to_owned(),
            serde_json::json!(true)
        ),
        (
            "clipboard.maxEntries".to_owned(),
            serde_json::json!({"unlimited": false, "value": 50})
        )
    ]));
    send(&Message::Initialize {
        request_id: "init".into(),
        protocol: PROTOCOL_NAME.into(),
        configuration
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::Initialized { .. }
    ));

    send(&Message::Invoke {
        request_id: "open".into(),
        generation: 1,
        entry_id: crate::VIEW_ID.into(),
        action_id: VIEW_OPEN_ACTION_ID.into()
    });
    let Message::Result {
        effect: NavigationEffect::Push {
            view_id, revision, ..
        },
        ..
    } = recv_non_invalidation()
    else {
        panic!("expected pushed clipboard view");
    };

    // Start PNG copy, then clear all entries while HostRequest is in-flight.
    send(&Message::ViewEvent {
        request_id: "copy-png".into(),
        generation: 1,
        view_id: view_id.clone(),
        revision,
        event: ViewEvent::ActionInvoked {
            item_id: Some(entry_id.clone()),
            action_id: crate::COPY_ACTION_ID.into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    });
    let Message::HostRequest {
        request_id: service_id,
        parent_request_id,
        generation,
        request: HostServiceRequest::WriteClipboard { .. }
    } = recv_non_invalidation()
    else {
        panic!("expected WriteClipboard host request");
    };
    assert!(png_path.exists());

    send(&Message::Invoke {
        request_id: "clear-while-copy".into(),
        generation: 1,
        entry_id: nanika_protocol::SETTINGS_ENTRY_ID.into(),
        action_id: crate::CLEAR_ACTION_ID.into()
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::Result {
            request_id,
            effect: NavigationEffect::None,
            ..
        } if request_id == "clear-while-copy"
    ));
    // Lease must still protect the PNG file until HostResponse settles.
    assert!(
        png_path.exists(),
        "PNG payload was deleted while WriteClipboard lease was active"
    );

    // Mismatched authority response must leave pending state, monitor gate, and PNG lease intact.
    send(&Message::HostResponse {
        request_id: service_id.clone(),
        parent_request_id: parent_request_id.clone(),
        generation: generation + 1,
        response: HostServiceResponse::ClipboardWritten { revision: 1 }
    });
    assert!(
        png_path.exists(),
        "PNG payload must stay protected while valid HostResponse is still pending"
    );

    // Matching HostResponse settles the copy, releases the lease, and removes the cleared PNG file.
    send(&Message::HostResponse {
        request_id: service_id,
        parent_request_id,
        generation,
        response: HostServiceResponse::ClipboardWritten { revision: 1 }
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::ViewUpdated {
            request_id,
            effect: NavigationEffect::Dismiss,
            ..
        } if request_id == "copy-png"
    ));
    for _ in 0..100 {
        if !png_path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        !png_path.exists(),
        "PNG payload must be deleted once the lease releases"
    );

    // Following copy confirms cleared item is gone from the store too.
    send(&Message::ViewEvent {
        request_id: "copy-after-settle".into(),
        generation: 1,
        view_id,
        revision,
        event: ViewEvent::ActionInvoked {
            item_id: Some(entry_id),
            action_id: crate::COPY_ACTION_ID.into(),
            invocation: nanika_protocol::ActionInvocation::Explicit
        }
    });
    assert!(matches!(
        recv_non_invalidation(),
        Message::Error {
            request_id: Some(id),
            error
        } if id == "copy-after-settle" && error.code == "unknown_action"
    ));

    drop(in_tx);
    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(root);
}
