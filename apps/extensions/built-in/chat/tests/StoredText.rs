use crate::StoredText;
use nanika_protocol::{TextDocumentIndex, TextRead};

#[test]
fn disk_source_preserves_unicode_beyond_the_previous_delivery_limit() {
    let source = format!("{}\r\n{}", "🌏中".repeat(600_000), "ending".repeat(1024));
    let mut stored = StoredText::default();
    stored.push_str(&source);
    let index = TextDocumentIndex::new("large".into(), "1".into(), &source).unwrap();
    assert!(index.document.total_chunks > 64);
    let mut restored = String::new();
    for ordinal in 0..index.document.total_chunks {
        let request = TextRead {
            document_id: "large".into(),
            revision: "1".into(),
            index: ordinal
        };
        restored.push_str(&stored.read_range(index.range(&request).unwrap()).unwrap());
    }
    assert_eq!(restored, source);
    stored.clear();
    stored.push_str("replacement");
    assert_eq!(stored.read_all().unwrap(), "replacement");
    assert!(stored.read_range(0..100).is_err());
}

#[test]
fn appends_and_independent_sources_never_alias() {
    let mut first = StoredText::default();
    let mut second = StoredText::default();
    first.push_str("a");
    first.push_str("世界");
    second.push_str("other");
    assert_eq!(first.read_range(1..7).unwrap(), "世界");
    assert!(first.read_range(2..4).is_err());
    first.clear();
    assert_eq!(second.read_all().unwrap(), "other");
}
