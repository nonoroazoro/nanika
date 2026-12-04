use crate::conversation_fixture as fixture;

use super::ConversationAdmission;
use nanika_protocol::ConversationEvent;

#[test]
fn streamed_publications_and_failed_operations_never_reopen_consumed_submissions() {
    let mut view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    admission.admit(&_submit(2), 1).unwrap();
    view.transcript.revision = 2;
    view.operation = Some(nanika_protocol::ConversationOperation {
        submission_id: 2.try_into().unwrap(),
        state: nanika_protocol::ConversationOperationState::Failed {
            message: "Native reply was lost.".into()
        }
    });
    admission.observe(&view, 2);
    assert!(admission.admit(&_submit(2), 2).is_err());
    assert!(admission.admit(&_submit(1), 2).is_err());
    admission.admit(&_submit(3), 1).unwrap();
}

#[test]
fn returning_to_the_same_binding_does_not_restore_old_input_authority() {
    let mut view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    view.binding = "second".into();
    admission.observe(&view, 2);
    assert!(admission.admit(&_submit(1), 2).is_err());
    view.binding = "session-binding".into();
    admission.observe(&view, 3);
    assert!(admission.admit(&_submit(1), 1).is_err());
    admission.admit(&_submit(1), 3).unwrap();
}

#[test]
fn permission_is_consumed_once_and_changed_consent_requires_a_current_revision() {
    let mut view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    view.permissions[0].description = "Read files in another workspace?".into();
    admission.observe(&view, 2);
    assert!(admission.admit(&_permission(), 1).is_err());
    admission.admit(&_permission(), 2).unwrap();
    view.permissions[0].description = "Read another file?".into();
    admission.observe(&view, 3);
    assert!(admission.admit(&_permission(), 3).is_err());
}

#[test]
fn revoked_and_republished_permissions_reject_old_input_without_retaining_history() {
    let mut view = fixture::view();
    let permission = view.permissions[0].clone();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    view.permissions.clear();
    admission.observe(&view, 2);
    assert!(admission._permissions.is_empty());
    assert!(admission.admit(&_permission(), 2).is_err());
    view.permissions.push(permission);
    admission.observe(&view, 3);
    assert!(admission.admit(&_permission(), 1).is_err());
    admission.admit(&_permission(), 3).unwrap();
}

#[test]
fn maximum_submission_sequence_cannot_wrap_or_replay() {
    let mut admission = ConversationAdmission::default();
    admission.observe(&fixture::view(), 1);
    admission.admit(&_submit(u32::MAX), 1).unwrap();
    assert!(admission.admit(&_submit(u32::MAX), 1).is_err());
    assert!(admission.admit(&_submit(1), 1).is_err());
    assert!(admission.snapshot(1).next_submission.is_none());
}

#[test]
fn snapshots_restore_host_sequence_and_pending_decisions_without_submitted_text() {
    let mut admission = ConversationAdmission::default();
    admission.observe(&fixture::view(), 1);
    assert_eq!(admission.snapshot(7).next_submission.unwrap().get(), 1);
    admission.admit(&_submit(4), 1).unwrap();
    admission.admit(&_permission(), 1).unwrap();
    let snapshot = admission.snapshot(7);
    assert_eq!(snapshot.route_id, 7);
    assert_eq!(snapshot.binding, "session-binding");
    assert_eq!(snapshot.next_submission.unwrap().get(), 5);
    assert_eq!(snapshot.consumed_permissions, ["permission-1"]);
    let encoded = serde_json::to_value(snapshot).unwrap();
    assert!(encoded.get("text").is_none());
    assert!(encoded.get("messages").is_none());
}

fn _submit(sequence: u32) -> ConversationEvent {
    ConversationEvent::TextSubmitted {
        binding: "session-binding".into(),
        control_id: "composer".into(),
        submission_id: sequence.try_into().unwrap(),
        text: "hello".into()
    }
}

fn _permission() -> ConversationEvent {
    ConversationEvent::PermissionSelected {
        binding: "session-binding".into(),
        request_id: "permission-1".into(),
        option_id: "allow-once".into()
    }
}

#[test]
fn selects_share_submission_replay_protection_with_prompts() {
    let view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    let event = ConversationEvent::OptionSelected {
        binding: view.binding.clone(),
        control_id: "model".into(),
        submission_id: 2.try_into().unwrap(),
        value: "b".into()
    };
    admission.admit(&event, 1).unwrap();
    assert!(admission.admit(&event, 1).is_err());
    assert!(admission.admit(&_submit(2), 1).is_err());
    admission.admit(&_submit(3), 1).unwrap();
}

#[test]
fn structured_prompts_share_the_same_submission_authority() {
    let view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    let event = ConversationEvent::PromptSubmitted {
        binding: view.binding.clone(),
        control_id: view.composer.id.clone(),
        submission_id: 2.try_into().unwrap(),
        parts: vec![nanika_protocol::ConversationPromptPart::Text {
            text: "hello".into()
        }]
    };
    admission.admit(&event, 1).unwrap();
    assert!(admission.admit(&event, 1).is_err());
    assert!(admission.admit(&_submit(2), 1).is_err());
    admission.admit(&_submit(3), 1).unwrap();
}

#[test]
fn prompt_file_attachments_require_host_authorization_bound_to_the_current_conversation() {
    use nanika_protocol::ConversationPromptPart;
    let mut view = fixture::view();
    let mut admission = ConversationAdmission::default();
    admission.observe(&view, 1);
    let file = ConversationPromptPart::File {
        id: "file-0".into(),
        name: "secret.txt".into(),
        path: std::env::temp_dir()
            .join("secret.txt")
            .to_string_lossy()
            .into_owned(),
        size: 42,
        image: false
    };
    let submit = |binding: &str, sequence: u32, part: ConversationPromptPart| {
        ConversationEvent::PromptSubmitted {
            binding: binding.into(),
            control_id: view.composer.id.clone(),
            submission_id: sequence.try_into().unwrap(),
            parts: vec![part]
        }
    };
    // Unregistered paths must be rejected without consuming the submission sequence.
    assert!(
        admission
            .admit(&submit(&view.binding, 1, file.clone()), 1)
            .is_err()
    );
    assert!(
        admission
            .authorize_attachments("other-binding", std::slice::from_ref(&file))
            .is_err()
    );
    admission
        .authorize_attachments(&view.binding, std::slice::from_ref(&file))
        .unwrap();
    // Tampering with host-verified metadata must fail.
    let mut tampered = file.clone();
    if let ConversationPromptPart::File { size, .. } = &mut tampered {
        *size = 99;
    }
    assert!(
        admission
            .admit(&submit(&view.binding, 1, tampered), 1)
            .is_err()
    );
    // Client-side editor ID reassignment still passes when path and verified metadata match.
    let mut renamed_id = file.clone();
    if let ConversationPromptPart::File { id, .. } = &mut renamed_id {
        *id = "editor-uuid".into();
    }
    admission
        .admit(&submit(&view.binding, 1, renamed_id), 1)
        .unwrap();
    // Switching conversation bindings revokes previously authorized files.
    view.binding = "second-binding".into();
    admission.observe(&view, 2);
    assert!(admission.admit(&submit(&view.binding, 1, file), 2).is_err());
}
