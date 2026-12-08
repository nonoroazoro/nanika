use super::HistoryRequests;
use nanika_extension_chat::session::SessionCommand;

#[test]
fn repeated_requests_keep_only_the_latest_pending_query_per_owner() {
    let mut requests = HistoryRequests::default();
    for query in ["first", "second", "latest"] {
        requests.push(
            7,
            SessionCommand::History {
                query: query.into(),
                cursor: None
            }
        );
    }
    assert!(requests.peek_next_owner().is_some());
    assert!(
        matches!(requests.next(), Some(SessionCommand::History { query, .. }) if query == "latest")
    );
    assert_eq!(requests.active, Some(7));
    assert!(requests.peek_next_owner().is_none());
    requests.active.take();
    assert!(requests.next().is_none());
}

#[test]
fn in_flight_results_keep_the_original_owner_when_another_session_requests_history() {
    let mut requests = HistoryRequests::default();
    requests.push(
        1,
        SessionCommand::History {
            query: "one".into(),
            cursor: None
        }
    );
    assert!(requests.next().is_some());
    requests.push(
        2,
        SessionCommand::History {
            query: "two".into(),
            cursor: None
        }
    );
    assert!(requests.next().is_none());
    assert_eq!(requests.active.take(), Some(1));
    assert!(
        matches!(requests.next(), Some(SessionCommand::History { query, .. }) if query == "two")
    );
    assert_eq!(requests.active.take(), Some(2));
    assert!(requests.peek_next_owner().is_none());
}

#[test]
fn transferring_history_moves_active_and_pending_result_authority() {
    let mut requests = HistoryRequests::default();
    requests.push(
        4,
        SessionCommand::History {
            query: "first".into(),
            cursor: None
        }
    );
    requests.next();
    requests.push(
        4,
        SessionCommand::History {
            query: "latest".into(),
            cursor: None
        }
    );
    requests.transfer(4, 9);
    assert_eq!(requests.active.take(), Some(9));
    assert!(
        matches!(requests.next(), Some(SessionCommand::History { query, .. }) if query == "latest")
    );
    assert_eq!(
        requests
            .failed(std::io::Error::other("disconnected"))
            .unwrap()
            .0,
        9
    );
    assert!(requests.next().is_none());
}

#[test]
fn peek_next_owner_and_discard_next_respect_active_ownership() {
    let mut requests = HistoryRequests::default();
    assert!(requests.peek_next_owner().is_none());

    requests.push(
        10,
        SessionCommand::History {
            query: "first".into(),
            cursor: None
        }
    );
    requests.push(
        20,
        SessionCommand::History {
            query: "second".into(),
            cursor: None
        }
    );
    assert_eq!(requests.peek_next_owner(), Some(10));
    requests.discard_next();
    assert_eq!(requests.peek_next_owner(), Some(20));

    assert!(requests.next().is_some());
    assert!(requests.peek_next_owner().is_none());
    requests.push(
        30,
        SessionCommand::History {
            query: "third".into(),
            cursor: None
        }
    );
    // Active request blocks peeking and discarding queued follow-ups.
    requests.discard_next();
    assert_eq!(requests.active.take(), Some(20));
    assert_eq!(requests.peek_next_owner(), Some(30));
}
