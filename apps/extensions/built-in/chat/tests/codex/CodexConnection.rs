use super::*;
use futures_lite::{
    future::{block_on, poll_once},
    io::Cursor
};
use serde_json::{Value, json};
use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering}
};

#[path = "FragmentedReader.rs"]
mod fragmented_reader;
#[path = "PartialWriter.rs"]
mod partial_writer;

#[test]
fn interrupted_read_retains_consumed_prefix_and_the_next_frame() {
    block_on(async {
        let ready = Arc::new(AtomicBool::new(false));
        let reader = fragmented_reader::FragmentedReader::new(
            b"{\"id\":7,\"res",
            b"ult\":{\"ok\":true}}\n{\"method\":\"turn/completed\",\"params\":{}}\n",
            Arc::clone(&ready)
        );
        let mut connection = open_connection(reader, Vec::new(), 256.try_into().unwrap());
        assert!(poll_once(connection.next()).await.is_none());
        assert_eq!(connection.received_bytes(), 12);
        ready.store(true, Ordering::Release);
        match connection.next().await.unwrap() {
            CodexMessage::Response { id, result } => {
                assert_eq!(id, 7);
                assert_eq!(result.unwrap(), json!({"ok": true}));
            }
            _ => panic!("lost the interrupted response")
        }
        assert!(
            matches!(connection.next().await.unwrap(), CodexMessage::Notification { method, params }
            if method == "turn/completed" && params == json!({}))
        );
    });
}

#[test]
fn frame_limit_resets_per_message_and_failure_retires_the_connection() {
    block_on(async {
        let frame = "{\"id\":1,\"result\":{}}";
        let wire = format!("{frame}\n{frame}\n{frame}\n");
        let mut connection = open_connection(
            Cursor::new(wire),
            Vec::new(),
            frame.len().try_into().unwrap()
        );
        for _ in 0..3 {
            connection.next().await.unwrap();
        }
        let ready = Arc::new(AtomicBool::new(true));
        let reader =
            fragmented_reader::FragmentedReader::new(b"{\"id\":1,", b"\"result\":{}}\n", ready);
        let mut oversized = open_connection(reader, Vec::new(), 12.try_into().unwrap());
        assert_eq!(
            oversized.next().await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            oversized.next().await.unwrap_err().kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(
            oversized
                .request(1, "turn/start", json!({}))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotConnected
        );
    });
}

#[test]
fn cancelled_partial_write_cannot_splice_or_retry_another_request() {
    block_on(async {
        let mut connection = open_connection(
            Cursor::new(Vec::<u8>::new()),
            partial_writer::PartialWriter::default(),
            256.try_into().unwrap()
        );
        assert!(
            poll_once(connection.request(1, "turn/start", json!({})))
                .await
                .is_none()
        );
        assert_eq!(connection.writer().bytes, b"{");
        assert_eq!(
            connection
                .request(2, "turn/start", json!({}))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(connection.writer().bytes, b"{");
    });
}

#[test]
fn rpc_preserves_server_ids_parameters_and_native_error_data() {
    block_on(async {
        let wire = concat!(
            "{\"id\":\"approval-9\",\"method\":\"item/commandExecution/requestApproval\",\"params\":{\"threadId\":\"thread-1\"}}\n",
            "{\"id\":4,\"error\":{\"code\":-32000,\"message\":\"failed\",\"data\":{\"kind\":\"missing\"}}}\n"
        );
        let mut connection =
            open_connection(Cursor::new(wire), Vec::new(), 1024.try_into().unwrap());
        let CodexMessage::Request { id, method, params } = connection.next().await.unwrap() else {
            panic!("expected approval")
        };
        assert_eq!(method, "item/commandExecution/requestApproval");
        assert_eq!(params["threadId"], "thread-1");
        connection
            .respond(id, Ok(json!({"decision": "decline"})))
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(connection.writer()).unwrap(),
            json!({"id": "approval-9", "result": {"decision": "decline"}})
        );
        let CodexMessage::Response { id, result } = connection.next().await.unwrap() else {
            panic!("expected error")
        };
        assert_eq!(id, 4);
        let error = result.unwrap_err();
        assert_eq!(error.code, -32000);
        assert_eq!(error.data, Some(json!({"kind": "missing"})));
    });
}

#[test]
fn malformed_ambiguous_or_truncated_frames_are_terminal() {
    block_on(async {
        for wire in [
            "[]\n",
            "{\"id\":null,\"result\":{}}\n",
            "{\"id\":1,\"result\":{},\"error\":{\"code\":1,\"message\":\"bad\"}}\n",
            "{\"id\":1,\"method\":\"turn/start\",\"result\":{}}\n",
            "{\"id\":1,\"error\":{\"message\":\"missing code\"}}\n",
            "{\"id\":1,\"result\":{}}",
            "{\"method\":1}\n",
            "{\"id\":1,\"result\":{},\"params\":{}}\n",
            "{\"jsonrpc\":\"1.0\",\"id\":1,\"result\":{}}\n"
        ] {
            let mut connection =
                open_connection(Cursor::new(wire), Vec::new(), 1024.try_into().unwrap());
            assert!(connection.next().await.is_err(), "{wire}");
            assert_eq!(
                connection.next().await.unwrap_err().kind(),
                io::ErrorKind::NotConnected,
                "{wire}"
            );
        }
    });
}

#[test]
fn stalled_input_times_out_without_retrying_a_partially_written_frame() {
    block_on(async {
        let mut connection = open_connection(
            Cursor::new(Vec::<u8>::new()),
            partial_writer::PartialWriter::default(),
            256.try_into().unwrap()
        );
        let error = connection
            .write_until(
                json!({"id": 1, "method": "turn/interrupt", "params": {}}),
                std::time::Instant::now() + std::time::Duration::from_millis(50)
            )
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(connection.writer().bytes, b"{");
        assert_eq!(
            connection
                .request(2, "turn/start", json!({}))
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotConnected
        );
        assert_eq!(connection.writer().bytes, b"{");
    });
}

#[test]
fn versioned_jsonrpc_handles_null_id_notifications_preserves_string_errors_and_rejects_ambiguous_frames()
 {
    use crate::jsonrpc::{JsonRpcMessage, JsonRpcStyle};
    let notif = JsonRpcMessage::parse(
        br#"{"jsonrpc":"2.0","id":null,"method":"session/update","params":{"ok":true}}"#,
        JsonRpcStyle::Versioned,
        "Test"
    )
    .unwrap();
    assert!(matches!(
        notif,
        JsonRpcMessage::Notification { method, params }
            if method == "session/update" && params["ok"] == true
    ));

    let str_err = JsonRpcMessage::parse(
        br#"{"jsonrpc":"2.0","id":5,"error":"upstream offline"}"#,
        JsonRpcStyle::Versioned,
        "Test"
    )
    .unwrap();
    assert!(matches!(
        str_err,
        JsonRpcMessage::Response { result: Err(ref err), .. }
            if err.code == -32000 && err.message == "upstream offline"
    ));

    for bad in [
        br#"{"jsonrpc":"2.0","id":null,"result":{}}"#.as_slice(),
        br#"{"jsonrpc":"2.0","id":1}"#.as_slice(),
        br#"{"jsonrpc":"2.0","id":1,"method":"m","result":{}}"#.as_slice(),
        br#"{"jsonrpc":"2.0","id":1,"result":{},"error":"boom"}"#.as_slice()
    ] {
        assert!(JsonRpcMessage::parse(bad, JsonRpcStyle::Versioned, "Test").is_err());
    }
}
