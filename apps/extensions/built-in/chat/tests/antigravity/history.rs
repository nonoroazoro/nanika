use super::*;
use crate::test_duplex::{duplex_pair, read_frame as _read_frame, write_frame as _write_frame};
use futures_lite::{
    future::{block_on, zip},
    io::BufReader
};
use std::sync::Mutex;

#[test]
fn lists_and_filters_sessions_over_acp() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(reader, writer, commands, |event| {
            events.lock().unwrap().push(event);
            Ok(())
        });

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            assert_eq!(init["method"], "initialize");
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::History {
                    query: "auth".into(),
                    cursor: None
                })
                .unwrap();

            let list = _read_frame(&mut peer_reader).await;
            assert_eq!(list["method"], "session/list");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": list["id"],
                    "result": {
                        "sessions": [
                            {"sessionId": "agy-1", "cwd": "/tmp/app", "title": "Fix OAuth login"},
                            {"sessionId": "agy-2", "cwd": "/tmp/app", "title": "Build charts"}
                        ]
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if !events.lock().unwrap().is_empty() {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let guard = events.lock().unwrap();
        let Some(SessionEvent::History(Ok(page))) = guard.first() else {
            panic!("expected history page");
        };
        assert_eq!(page.sessions.len(), 1);
        assert_eq!(page.sessions[0].session_id, "agy-1");
        assert_eq!(page.sessions[0].title.as_deref(), Some("Fix OAuth login"));
    });
}

#[test]
fn empty_query_forwards_cursor_and_sanitizes_control_char_titles() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(reader, writer, commands, |event| {
            events.lock().unwrap().push(event);
            Ok(())
        });

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::History {
                    query: String::new(),
                    cursor: Some("cursor-page-2".into())
                })
                .unwrap();

            let list = _read_frame(&mut peer_reader).await;
            assert_eq!(list["method"], "session/list");
            assert_eq!(list["params"]["cursor"], "cursor-page-2");
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": list["id"],
                    "result": {
                        "nextCursor": "cursor-page-3",
                        "sessions": [
                            {"sessionId": "agy-ctrl", "cwd": "/tmp/app", "title": "Line1\nLine2\x07"},
                            {"sessionId": "agy-blank", "cwd": "/tmp/app", "title": "\n\t\x1b"}
                        ]
                    }
                })
            )
            .await;

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if !events.lock().unwrap().is_empty() {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();

        let guard = events.lock().unwrap();
        let Some(SessionEvent::History(Ok(page))) = guard.first() else {
            panic!("expected history page");
        };
        assert_eq!(page.next_cursor.as_deref(), Some("cursor-page-3"));
        assert_eq!(page.sessions.len(), 2);
        assert_eq!(page.sessions[0].title.as_deref(), Some("Line1Line2"));
        assert_eq!(page.sessions[1].title, None);
    });
}

#[test]
fn method_not_found_maps_cleanly_and_invalid_cursor_is_dropped() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(reader, writer, commands, |event| {
            events.lock().unwrap().push(event);
            Ok(())
        });

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::History {
                    query: String::new(),
                    cursor: None
                })
                .unwrap();
            let first = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": first["id"],
                    "result": {
                        "nextCursor": "bad\ncursor",
                        "sessions": [{"sessionId": "agy-ok", "cwd": "/tmp/app", "title": "Valid"}]
                    }
                })
            )
            .await;

            sender
                .try_send(SessionCommand::History {
                    query: String::new(),
                    cursor: None
                })
                .unwrap();
            let second = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({
                    "jsonrpc": "2.0",
                    "id": second["id"],
                    "error": {"code": -32601, "message": "Method not found"}
                })
            )
            .await;

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if events.lock().unwrap().len() >= 2 {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
        let guard = events.lock().unwrap();
        let Some(SessionEvent::History(Ok(first_page))) = guard.first() else {
            panic!("expected first history page");
        };
        assert_eq!(first_page.next_cursor, None);
        let Some(SessionEvent::History(Err(err))) = guard.get(1) else {
            panic!("expected mapped history error");
        };
        assert!(
            err.to_string()
                .contains("does not support listing conversation history")
        );
    });
}

#[test]
fn filtered_history_breaks_early_once_page_is_full_and_handles_max_cursor() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(reader, writer, commands, |event| {
            events.lock().unwrap().push(event);
            Ok(())
        });

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            sender
                .try_send(SessionCommand::History {
                    query: "match".into(),
                    cursor: None
                })
                .unwrap();
            let first = _read_frame(&mut peer_reader).await;
            let entries: Vec<Value> = (0..31)
                .map(|i| json!({"sessionId": format!("agy-{i}"), "cwd": "/tmp", "title": "match item"}))
                .collect();
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc": "2.0", "id": first["id"], "result": {"nextCursor": "page-2", "sessions": entries}})
            )
            .await;

            // Oversized cursor short-circuits before issuing any upstream RPCs.
            sender
                .try_send(SessionCommand::History {
                    query: "match".into(),
                    cursor: Some(usize::MAX.to_string())
                })
                .unwrap();

            loop {
                async_io::Timer::after(std::time::Duration::from_millis(5)).await;
                if events.lock().unwrap().len() >= 2 {
                    break;
                }
            }
            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
        let guard = events.lock().unwrap();
        let Some(SessionEvent::History(Ok(page1))) = guard.first() else {
            panic!("expected page1");
        };
        assert_eq!(page1.sessions.len(), 30);
        assert_eq!(page1.next_cursor.as_deref(), Some("30"));
        let Some(SessionEvent::History(Ok(page2))) = guard.get(1) else {
            panic!("expected page2");
        };
        assert!(page2.sessions.is_empty());
    });
}

#[test]
fn idle_server_request_receives_method_not_found_reply() {
    block_on(async {
        let ((reader, writer), (peer_rx, mut peer_writer)) = duplex_pair();
        let mut peer_reader = BufReader::new(peer_rx);

        let (mut sender, commands) = futures_channel::mpsc::channel(4);
        let events = Mutex::new(Vec::new());
        let task = run(reader, writer, commands, |event| {
            events.lock().unwrap().push(event);
            Ok(())
        });

        let script = async {
            let init = _read_frame(&mut peer_reader).await;
            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":init["id"],"result":{}})
            )
            .await;

            _write_frame(
                &mut peer_writer,
                &json!({"jsonrpc":"2.0","id":"srv-idle-1","method":"session/ping","params":{}})
            )
            .await;
            let reply = _read_frame(&mut peer_reader).await;
            assert_eq!(reply["id"], "srv-idle-1");
            assert_eq!(reply["error"]["code"], -32601);

            sender.close_channel();
        };

        let (result, ()) = zip(task, script).await;
        result.unwrap();
    });
}
