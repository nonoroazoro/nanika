use super::*;
use crate::codex::open_connection;

#[test]
fn native_turn_duration_takes_precedence_over_timestamp_precision() {
    assert_eq!(
        duration(&json!({"durationMs":58123,"startedAt":100,"completedAt":159})),
        Some(58123)
    );
    assert_eq!(
        duration(&json!({"startedAt":100,"completedAt":158})),
        Some(58000)
    );
    assert_eq!(duration(&json!({"startedAt":100,"completedAt":99})), None);
    assert_eq!(duration(&json!({"startedAt":100})), None);
    assert_eq!(duration(&json!({"durationMs":604800001})), None);
}

#[test]
fn paginated_timing_requests_metadata_only_and_joins_by_native_turn_identity() {
    futures_lite::future::block_on(async {
        let wire = [
            json!({"id":1,"result":{"data":[{"id":"newer","durationMs":4}],"nextCursor":"older"}}),
            json!({"id":2,"result":{"data":[{"id":"wanted","durationMs":58123}],"nextCursor":null}})
        ]
        .into_iter()
        .map(|value| format!("{value}\n"))
        .collect::<String>();
        let mut output = Vec::new();
        let mut connection = open_connection(
            futures_lite::io::Cursor::new(wire.into_bytes()),
            &mut output,
            1048576.try_into().unwrap()
        );
        let events = std::sync::Mutex::new(Vec::new());
        let mut request = 0;
        publish(&mut connection, &mut request, "thread", &|event| {
            events.lock().unwrap().push(event);
            Ok(())
        })
        .await
        .unwrap();
        assert!(events.lock().unwrap().iter().any(|event| matches!(event, crate::session::SessionEvent::TurnTiming { turn_id, duration_ms: Some(58123), .. } if turn_id == "wanted")));
        drop(connection);
        let requests: Vec<Value> = output
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["params"]["itemsView"], "notLoaded");
        assert_eq!(requests[1]["params"]["cursor"], "older");
    });
}
