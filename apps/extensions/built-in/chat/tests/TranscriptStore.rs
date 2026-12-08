use super::TranscriptStore;
use nanika_extension_chat::{ProviderMessage, ProviderToolStatus};
use nanika_protocol::{
    ConversationMessageRole, ConversationMessageSeverity, SourceChunk, SourceRead, TranscriptRead
};

fn _assistant(id: &str, text: &str) -> ProviderMessage {
    ProviderMessage::new(id.into(), ConversationMessageRole::Assistant, text.into())
}

#[test]
fn replay_staging_does_not_leak_before_commit_loaded() {
    let mut store = TranscriptStore::default();
    store.push_user("draft prompt");
    store.begin_loading("s-1".into());
    assert!(store.is_loading());
    assert!(store.is_loading_session("s-1"));

    store.apply_message("s-1", Some("other"), &_assistant("m-1", "replayed"), false);
    assert_eq!(store._messages.len(), 1);

    store.commit_loaded(false);
    assert!(!store.is_loading());
    assert_eq!(store._messages.len(), 1);
    assert!(store.messages()[0].text.equals("replayed"));
}

#[test]
fn commit_loaded_on_same_session_preserves_unacknowledged_prompts() {
    let mut store = TranscriptStore::default();
    store.push_user("queued follow-up");
    store.begin_loading("s-1".into());
    store.apply_message("s-1", Some("s-1"), &_assistant("m-1", "history"), false);
    store.commit_loaded(true);

    assert_eq!(store._messages.len(), 2);
    assert!(store.messages()[0].text.equals("history"));
    assert!(store.messages()[1].text.equals("queued follow-up"));

    let source = store.source("bind");
    let chunk = store
        .read_source(
            "bind",
            &SourceRead::Transcript(TranscriptRead::Index {
                source,
                offset: 0,
                since: 0
            })
        )
        .unwrap();
    let SourceChunk::Transcript { entries, .. } = chunk else {
        panic!("expected transcript index chunk");
    };
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].preview, "queued follow-up");
}

#[test]
fn incremental_delta_reads_return_only_changed_ordinals() {
    let mut store = TranscriptStore::default();
    store.apply_message("s-1", Some("s-1"), &_assistant("a-1", "first"), false);
    let baseline = store.source("bind");
    store.apply_message("s-1", Some("s-1"), &_assistant("a-2", "second"), false);
    let current = store.source("bind");

    let chunk = store
        .read_source(
            "bind",
            &SourceRead::Transcript(TranscriptRead::Index {
                source: current,
                offset: 0,
                since: baseline.revision
            })
        )
        .unwrap();
    let SourceChunk::Transcript { entries, .. } = chunk else {
        panic!("expected transcript index chunk");
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].ordinal, 1);
}

#[test]
fn mark_tools_interrupted_and_record_error_preserve_transcript_invariants() {
    let mut store = TranscriptStore::default();
    let mut tool = ProviderMessage::new(
        "tool-1".into(),
        ConversationMessageRole::Tool,
        "shell".into()
    );
    tool.activity = true;
    tool.status = Some(ProviderToolStatus::InProgress);
    store.apply_message("s-1", Some("s-1"), &tool, false);
    store.apply_message("s-1", Some("s-1"), &_assistant("empty", ""), false);

    store.mark_tools_interrupted();
    assert!(store.messages()[0].tool.as_ref().unwrap().interrupted);

    store.record_error("turn aborted", None);
    let last = store.messages().back().unwrap();
    assert_eq!(last.role, ConversationMessageRole::System);
    assert_eq!(last.severity, Some(ConversationMessageSeverity::Error));
    assert!(last.text.equals("turn aborted"));
    assert_eq!(store._messages.len(), 2);
}

#[test]
fn changes_index_stays_bounded_to_message_count_across_repeated_updates() {
    let mut store = TranscriptStore::default();
    for index in 0..20 {
        store.apply_message(
            "s-1",
            Some("s-1"),
            &_assistant(&format!("m-{index}"), "initial"),
            false
        );
    }
    for index in [19, 2, 19, 2, 0] {
        store.apply_message(
            "s-1",
            Some("s-1"),
            &_assistant(&format!("m-{index}"), "updated"),
            false
        );
    }
    assert_eq!(store._changes.len(), store._messages.len());
}

#[test]
fn clear_loading_empties_staged_messages_and_positions() {
    let mut store = TranscriptStore::default();
    store.begin_loading("s-1".into());
    store.apply_message("s-1", Some("s-1"), &_assistant("m-1", "staged"), false);
    assert!(store.is_loading());
    assert!(!store._loading_messages.is_empty());
    assert!(!store._loading_positions.is_empty());

    store.clear_loading();
    assert!(!store.is_loading());
    assert!(store._loading_messages.is_empty());
    assert!(store._loading_positions.is_empty());
}
