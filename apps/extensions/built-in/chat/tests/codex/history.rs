use super::*;
use futures_lite::{future::block_on, io::Cursor};
use std::sync::Mutex;

#[test]
fn paginated_history_replays_every_item_in_native_order_without_eviction() {
    block_on(async {
        let mut wire = Vec::new();
        for page in 0..5 {
            let data: Vec<_> = (0..16).map(|index| {
                let id = 100 - page * 16 - index;
                json!({"turnId": format!("turn-{id}"), "startedAtMs": 1700000000123_i64, "item": {"type": "agentMessage", "id": format!("item-{id}"), "text": format!("{id};")}})
            }).collect();
            let mut bytes = serde_json::to_vec(&json!({"id": page+1, "result": {"data": data, "nextCursor": if page == 4 { Value::Null } else { json!(format!("page-{}", page+1)) }}})).unwrap();
            bytes.push(b'\n');
            wire.extend(bytes);
        }
        wire.extend(b"{\"id\":6,\"result\":{\"data\":[],\"nextCursor\":null}}\n");
        let mut output = Vec::new();
        let mut connection = CodexConnection::new(
            Cursor::new(wire),
            &mut output,
            1_048_576.try_into().unwrap()
        );
        let events = Mutex::new(Vec::new());
        let callback = |event| {
            events.lock().unwrap().push(event);
            Ok(())
        };
        let mut request = 0;
        hydrate(&mut connection, &mut request, &json!({"thread": {"id": "thread", "historyMode": "paginated", "status": {"type": "idle"}}}), &callback).await.unwrap();
        assert_eq!(request, 6);
        let events = events.lock().unwrap();
        for event in events.iter() {
            if let SessionEvent::Message { message, .. } = event {
                assert_eq!(message.timestamp, Some(1700000000));
            }
        }
        let text = _text(&events);
        assert_eq!(text.first().unwrap(), "21;");
        assert_eq!(text.last().unwrap(), "100;");
        assert_eq!(text.len(), 80);
        let requests: Vec<Value> = output
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        assert!(
            requests[..5]
                .iter()
                .all(|request| request["method"] == "thread/items/list"
                    && request["params"]["sortDirection"] == "desc")
        );
    });
}

#[test]
fn legacy_history_uses_full_turn_pages_and_a_cursor_cycle_publishes_no_partial_replay() {
    block_on(async {
        let wire = concat!(
            "{\"id\":1,\"result\":{\"data\":[{\"id\":\"turn2\",\"status\":\"completed\",\"itemsView\":\"full\",\"items\":[{\"type\":\"agentMessage\",\"id\":\"m2\",\"text\":\"new\"}]}],\"nextCursor\":\"older\"}}\n",
            "{\"id\":2,\"result\":{\"data\":[{\"id\":\"turn1\",\"status\":\"completed\",\"itemsView\":\"full\",\"items\":[{\"type\":\"agentMessage\",\"id\":\"m1\",\"text\":\"old\"}]}],\"nextCursor\":null}}\n"
        );
        let mut output = Vec::new();
        let mut connection =
            CodexConnection::new(Cursor::new(wire), &mut output, 4096.try_into().unwrap());
        let events = Mutex::new(Vec::new());
        let callback = |event| {
            events.lock().unwrap().push(event);
            Ok(())
        };
        hydrate(
            &mut connection,
            &mut 0,
            &json!({"thread": {"id": "thread", "historyMode": "legacy"}}),
            &callback
        )
        .await
        .unwrap();
        assert_eq!(_text(&events.lock().unwrap()), ["old", "new"]);
        let first: Value =
            serde_json::from_slice(output.split(|byte| *byte == b'\n').next().unwrap()).unwrap();
        assert_eq!(first["method"], "thread/turns/list");
        assert_eq!(first["params"]["itemsView"], "full");
        let repeated = wire.replace("\"nextCursor\":null", "\"nextCursor\":\"older\"");
        let mut connection =
            CodexConnection::new(Cursor::new(repeated), Vec::new(), 4096.try_into().unwrap());
        let events = Mutex::new(Vec::new());
        let callback = |event| {
            events.lock().unwrap().push(event);
            Ok(())
        };
        assert!(
            hydrate(
                &mut connection,
                &mut 0,
                &json!({"thread": {"id": "thread"}}),
                &callback
            )
            .await
            .is_err()
        );
        assert!(events.lock().unwrap().is_empty());
    });
}

fn _text(events: &[SessionEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| {
            if let SessionEvent::Message { message, .. } = event
                && message.role == nanika_protocol::ConversationMessageRole::Assistant
            {
                Some(message.text.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn list_forwards_native_title_search_and_opaque_cursor_without_local_filtering() {
    block_on(async {
        let wire = format!(
            "{}\n",
            json!({"id":1,"result":{"data":[{"id":"native-match","cwd":"/tmp","name":"Native matching result"}],"nextCursor":"opaque-next"}})
        );
        let mut output = Vec::new();
        let mut connection = CodexConnection::new(
            Cursor::new(wire.into_bytes()),
            &mut output,
            1_048_576.try_into().unwrap()
        );
        let page = list(
            &mut connection,
            &mut 0,
            "标题 search",
            Some("opaque-current".into()),
            |_, _| Ok(())
        )
        .await
        .unwrap();
        assert_eq!(page.sessions.len(), 1);
        assert_eq!(page.next_cursor.as_deref(), Some("opaque-next"));
        let sent: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(sent["method"], "thread/list");
        assert_eq!(
            sent["params"],
            json!({"cursor":"opaque-current","limit":50,"sortKey":"updated_at","searchTerm":"标题 search","modelProviders":[]})
        );
    });
}

#[test]
fn inventory_initializes_without_account_config_or_model_requests() {
    block_on(async {
        let wire =
            b"{\"id\":1,\"result\":{}}\n{\"id\":2,\"result\":{\"data\":[],\"nextCursor\":null}}\n";
        let (mut sender, commands) = futures_channel::mpsc::channel(2);
        sender
            .try_send(crate::session::SessionCommand::History {
                query: "name".into(),
                cursor: None
            })
            .unwrap();
        drop(sender);
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let received = events.clone();
        run(crate::ProviderSession {
            reader: Box::new(Cursor::new(wire.to_vec())),
            writer: Box::new(Cursor::new(Vec::new())),
            directory: std::env::temp_dir(),
            initial: None,
            commands,
            events: Box::new(move |event| {
                received.lock().unwrap().push(event);
                Ok(())
            })
        })
        .await
        .unwrap();
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], SessionEvent::History(Ok(page)) if page.sessions.is_empty()));
    });
}

#[test]
fn history_transport_exits_on_fatal_io_error_and_stays_open_on_rpc_error() {
    block_on(async {
        let fatal_wire = b"{\"id\":1,\"result\":{}}\n";
        let (mut sender, commands) = futures_channel::mpsc::channel(2);
        sender
            .try_send(crate::session::SessionCommand::History {
                query: String::new(),
                cursor: None
            })
            .unwrap();
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let received = events.clone();
        let result = run(crate::ProviderSession {
            reader: Box::new(Cursor::new(fatal_wire.to_vec())),
            writer: Box::new(Cursor::new(Vec::new())),
            directory: std::env::temp_dir(),
            initial: None,
            commands,
            events: Box::new(move |event| {
                received.lock().unwrap().push(event);
                Ok(())
            })
        })
        .await;
        assert!(
            result.is_err(),
            "fatal EOF must terminate the history worker for restart"
        );
        assert!(matches!(
            events.lock().unwrap().as_slice(),
            [SessionEvent::History(Err(_))]
        ));

        let rpc_wire = concat!(
            "{\"id\":1,\"result\":{}}\n",
            "{\"id\":2,\"error\":{\"code\":-32000,\"message\":\"temporary rpc error\"}}\n",
            "{\"id\":3,\"result\":{\"data\":[],\"nextCursor\":null}}\n"
        );
        let (mut sender, commands) = futures_channel::mpsc::channel(2);
        sender
            .try_send(crate::session::SessionCommand::History {
                query: "first".into(),
                cursor: None
            })
            .unwrap();
        sender
            .try_send(crate::session::SessionCommand::History {
                query: "second".into(),
                cursor: None
            })
            .unwrap();
        drop(sender);
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let received = events.clone();
        run(crate::ProviderSession {
            reader: Box::new(Cursor::new(rpc_wire.as_bytes().to_vec())),
            writer: Box::new(Cursor::new(Vec::new())),
            directory: std::env::temp_dir(),
            initial: None,
            commands,
            events: Box::new(move |event| {
                received.lock().unwrap().push(event);
                Ok(())
            })
        })
        .await
        .unwrap();
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[0], SessionEvent::History(Err(_))));
        assert!(matches!(&events[1], SessionEvent::History(Ok(page)) if page.sessions.is_empty()));
    });
}
