use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc
};

use nanika_protocol::{
    ExtensionStateFailureKind, ExtensionStateRequest, ExtensionStateResponse, Message
};

use crate::{ExtensionInstance, ExtensionStateConnection, ExtensionStateDispatcher};

#[test]
fn exit_before_attachment_cannot_restore_state_authority() {
    let connection = ExtensionStateConnection::default();
    assert!(matches!(connection.dispatch(Ok(None)), Some(Ok(None))));
    let connected = Arc::new(AtomicBool::new(true));
    let instance = Arc::new(ExtensionInstance::new());
    let (pending, _) = mpsc::sync_channel(1);
    let (input, output) = mpsc::sync_channel(1);
    connection.attach(ExtensionStateDispatcher {
        connected: connected.clone(),
        pending,
        input,
        instance: instance.clone(),
        access: None
    });
    assert!(!connected.load(Ordering::Acquire));
    assert!(
        connection
            .dispatch(Ok(Some(Message::StateRequest {
                request_id: "late".into(),
                request: ExtensionStateRequest::Read {}
            })))
            .is_none()
    );
    assert!(matches!(
        output.try_recv().unwrap().message,
        Message::StateResponse {
            response: ExtensionStateResponse::Failed {
                kind: ExtensionStateFailureKind::StaleInstance
            },
            ..
        }
    ));
    assert!(instance.is_active());
    connection.close();
}

#[test]
fn ordinary_frames_pass_through_and_unconfigured_state_fails_explicitly() {
    let connection = ExtensionStateConnection::default();
    assert!(matches!(
        connection.dispatch(Ok(Some(Message::CandidatesChanged))),
        Some(Ok(Some(Message::CandidatesChanged)))
    ));
    assert!(matches!(
        connection.dispatch(Ok(Some(Message::StateRequest {
            request_id: "early".into(),
            request: ExtensionStateRequest::Read {}
        }))),
        Some(Err(_))
    ));
}

#[test]
fn close_drops_late_state_requests_and_retains_disconnect_linkage() {
    let connection = ExtensionStateConnection::default();
    let connected = Arc::new(AtomicBool::new(true));
    let instance = Arc::new(ExtensionInstance::new());
    let (pending, _) = mpsc::sync_channel(1);
    let (input, _output) = mpsc::sync_channel(1);
    connection.attach(ExtensionStateDispatcher {
        connected: connected.clone(),
        pending,
        input,
        instance,
        access: None
    });
    connection.close();
    assert!(connected.load(Ordering::Acquire));
    assert!(
        connection
            .dispatch(Ok(Some(Message::StateRequest {
                request_id: "late-shutdown".into(),
                request: ExtensionStateRequest::Read {}
            })))
            .is_none()
    );
    assert!(connected.load(Ordering::Acquire));
    connection.disconnect();
    assert!(!connected.load(Ordering::Acquire));
}
