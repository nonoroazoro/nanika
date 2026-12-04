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
    assert!(requests.ready());
    assert!(
        matches!(requests.next(), Some(SessionCommand::History { query, .. }) if query == "latest")
    );
    assert_eq!(requests.active, Some(7));
    assert!(!requests.ready());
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
    assert!(!requests.ready());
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
