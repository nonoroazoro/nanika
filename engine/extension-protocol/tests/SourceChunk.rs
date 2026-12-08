use nanika_protocol::{
    ConversationMessage, ConversationMessageRole, SourceChunk, SourceRead, TextDocumentIndex,
    TranscriptEntry, TranscriptRead, TranscriptSource
};

fn _page() -> (SourceRead, SourceChunk) {
    let source = TranscriptSource {
        id: "source".into(),
        revision: 2,
        count: 10_000
    };
    let entries = (0..64)
        .map(|ordinal| TranscriptEntry {
            ordinal,
            preview: format!("Question {ordinal}"),
            message: ConversationMessage {
                id: format!("item-{ordinal}"),
                role: ConversationMessageRole::User,
                severity: None,
                label: None,
                interrupted: false,
                explanation: None,
                details: None,
                document: TextDocumentIndex::new(format!("text-{ordinal}"), "1".into(), "Hello")
                    .unwrap()
                    .document
            }
        })
        .collect();
    (
        SourceRead::Transcript(TranscriptRead::Index {
            source: source.clone(),
            offset: 0,
            since: 0
        }),
        SourceChunk::Transcript {
            source,
            offset: 0,
            next: Some(64),
            entries
        }
    )
}

#[test]
fn bounded_pages_reject_aliases_overlapping_cursors_and_foreign_sources() {
    let (request, chunk) = _page();
    chunk.validate_for(&request).unwrap();
    for mutate in 0..5 {
        let mut chunk = chunk.clone();
        let SourceChunk::Transcript {
            source,
            next,
            entries,
            ..
        } = &mut chunk
        else {
            unreachable!()
        };
        match mutate {
            0 => source.id = "foreign".into(),
            1 => *next = Some(63),
            2 => entries[1].message.id = entries[0].message.id.clone(),
            3 => entries[1].message.document.id = entries[0].message.document.id.clone(),
            _ => entries[0].preview = "中".repeat(257)
        }
        assert!(chunk.validate_for(&request).is_err());
    }
}

#[test]
fn full_index_cannot_silently_omit_records_but_delta_may_be_sparse() {
    let (mut request, mut chunk) = _page();
    let SourceChunk::Transcript { entries, .. } = &mut chunk else {
        unreachable!()
    };
    entries.remove(10);
    assert!(chunk.validate_for(&request).is_err());
    let SourceRead::Transcript(TranscriptRead::Index { since, .. }) = &mut request else {
        unreachable!()
    };
    *since = 1;
    chunk.validate_for(&request).unwrap();
}
