use nanika_protocol::{TextDocumentIndex, TextRead};

#[test]
fn indexes_unicode_without_cutting_characters_and_counts_crlf_lines() {
    let text = format!(
        "{}\r\n你好\n",
        "😀".repeat(nanika_protocol::DETAIL_TEXT_BATCH_CHARS)
    );
    let index = TextDocumentIndex::new("doc".into(), "revision".into(), &text).unwrap();
    assert_eq!(
        index.document.utf16_length,
        2 * nanika_protocol::DETAIL_TEXT_BATCH_CHARS + 5
    );
    assert_eq!(index.document.line_count, 3);
    assert_eq!(
        index.document.max_line_length,
        2 * nanika_protocol::DETAIL_TEXT_BATCH_CHARS
    );
    assert_eq!(index.document.total_chunks, 2);
    let mut restored = String::new();
    for chunk in 0..2 {
        let request = TextRead {
            document_id: "doc".into(),
            revision: "revision".into(),
            index: chunk
        };
        let response = index.read(&text, &request).unwrap();
        response.validate_for(&request).unwrap();
        restored.push_str(&response.value);
    }
    assert_eq!(restored, text);
}

#[test]
fn rejects_stale_revision_wrong_document_and_out_of_bounds_reads() {
    let index = TextDocumentIndex::new("doc".into(), "current".into(), "text").unwrap();
    for request in [
        TextRead {
            document_id: "doc".into(),
            revision: "old".into(),
            index: 0
        },
        TextRead {
            document_id: "other".into(),
            revision: "current".into(),
            index: 0
        },
        TextRead {
            document_id: "doc".into(),
            revision: "current".into(),
            index: 1
        }
    ] {
        assert!(index.read("text", &request).is_err());
    }
}

#[test]
fn keeps_empty_and_boundary_documents_valid() {
    let empty = TextDocumentIndex::new("doc".into(), "empty".into(), "").unwrap();
    assert_eq!(empty.document.line_count, 1);
    assert_eq!(empty.document.max_line_length, 0);
    assert_eq!(empty.document.total_chunks, 1);
    let text = "x".repeat(nanika_protocol::DETAIL_TEXT_BATCH_CHARS * 65);
    let index = TextDocumentIndex::new("doc".into(), "long".into(), &text).unwrap();
    assert_eq!(index.document.total_chunks, 65);
    let request = TextRead {
        document_id: "doc".into(),
        revision: "long".into(),
        index: 64
    };
    assert_eq!(
        index.read(&text, &request).unwrap().value.len(),
        nanika_protocol::DETAIL_TEXT_BATCH_CHARS
    );
}

#[test]
fn incremental_index_matches_whole_source_across_chunk_and_crlf_boundaries() {
    let fragments = [
        "😀".repeat(nanika_protocol::DETAIL_TEXT_BATCH_CHARS),
        "\r".into(),
        "\n世界".into(),
        "\nend".into()
    ];
    let mut incremental = TextDocumentIndex::new("doc".into(), "r1".into(), "").unwrap();
    let mut source = String::new();
    for fragment in fragments {
        source.push_str(&fragment);
        incremental.append(&fragment, "r2".into()).unwrap();
        let whole = TextDocumentIndex::new("doc".into(), "r2".into(), &source).unwrap();
        assert_eq!(incremental.document, whole.document);
        for index in 0..whole.document.total_chunks {
            let read = TextRead {
                document_id: "doc".into(),
                revision: "r2".into(),
                index
            };
            assert_eq!(
                incremental.read(&source, &read).unwrap(),
                whole.read(&source, &read).unwrap()
            );
        }
    }
}

#[test]
fn failed_append_leaves_document_and_ranges_unmodified() {
    let source = "hello".to_owned();
    let mut index = TextDocumentIndex::new("doc".into(), "r1".into(), &source).unwrap();
    let expected = index.document.clone();
    assert!(index.append(" world", "".into()).is_err());
    assert!(index.append(" world", "bad revision".into()).is_err());
    assert_eq!(index.document, expected);
    assert_eq!(
        index
            .read(
                &source,
                &TextRead {
                    document_id: "doc".into(),
                    revision: "r1".into(),
                    index: 0
                }
            )
            .unwrap()
            .value,
        source
    );
}
