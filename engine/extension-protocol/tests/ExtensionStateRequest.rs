use nanika_protocol::{
    ExtensionStateRequest, ExtensionStateResponse, Message, read_frame, write_frame
};
use serde_json::json;

#[test]
fn state_frames_have_no_view_or_caller_selected_namespace() {
    for message in [
        Message::StateResponse {
            request_id: "read".into(),
            response: ExtensionStateResponse::Read {
                schema_version: 1,
                revision: 7,
                value: json!({"id":"native"})
            }
        },
        Message::StateRequest {
            request_id: "read".into(),
            request: ExtensionStateRequest::Read {}
        },
        Message::StateRequest {
            request_id: "replace".into(),
            request: ExtensionStateRequest::Replace {
                expected_revision: 7,
                value: json!({"id": "native-一"})
            }
        },
        Message::StateResponse {
            request_id: "replace".into(),
            response: ExtensionStateResponse::Replaced { revision: 8 }
        },
        Message::StateResponse {
            request_id: "stale".into(),
            response: ExtensionStateResponse::Conflict {
                current_revision: 8
            }
        }
    ] {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &message).unwrap();
        assert_eq!(read_frame(&mut bytes.as_slice()).unwrap(), Some(message));
    }
    for field in ["extensionId", "path", "viewId", "instanceId"] {
        let mut request = json!({"operation": "read"});
        request[field] = json!("foreign-authority");
        assert!(serde_json::from_value::<ExtensionStateRequest>(request).is_err());
    }
}
