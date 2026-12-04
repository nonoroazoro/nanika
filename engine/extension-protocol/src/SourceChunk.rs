use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SourceChunk {
    Text {
        chunk: crate::TextChunk
    },
    Transcript {
        source: crate::TranscriptSource,
        offset: usize,
        next: Option<usize>,
        entries: Vec<crate::TranscriptEntry>
    }
}
impl SourceChunk {
    pub fn validate_for(&self, request: &crate::SourceRead) -> Result<(), String> {
        request.validate()?;
        match (self, request) {
            (Self::Text { chunk }, crate::SourceRead::Text(read)) => chunk.validate_for(read),
            (
                Self::Text { chunk },
                crate::SourceRead::Transcript(crate::TranscriptRead::Text { read, .. })
            ) => chunk.validate_for(read),
            (
                Self::Transcript {
                    source,
                    offset,
                    next,
                    entries
                },
                crate::SourceRead::Transcript(crate::TranscriptRead::Index {
                    source: expected,
                    offset: requested,
                    since
                })
            ) => {
                if source != expected
                    || offset != requested
                    || entries.len() > 64
                    || next.is_some_and(|next| next <= *offset || next >= source.count)
                {
                    return Err("transcript response does not match its bounded read".into());
                }
                if *since == 0
                    && (entries
                        .iter()
                        .enumerate()
                        .any(|(index, entry)| entry.ordinal != offset + index)
                        || next.unwrap_or(source.count) != offset + entries.len())
                {
                    return Err("full transcript index page has missing ordinals".into());
                }
                let mut previous = None;
                let mut identities = std::collections::HashSet::new();
                let mut documents = std::collections::HashSet::new();
                for entry in entries {
                    if entry.ordinal < *offset
                        || entry.ordinal >= source.count
                        || previous.is_some_and(|ordinal| entry.ordinal <= ordinal)
                        || entry.preview.chars().count() > 256
                        || entry
                            .preview
                            .chars()
                            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
                    {
                        return Err("invalid transcript entry order or preview".into());
                    }
                    if !identities.insert(&entry.message.id)
                        || !documents.insert(&entry.message.document.id)
                        || next.is_some_and(|next| entry.ordinal >= next)
                    {
                        return Err("transcript entry identity or continuation is invalid".into());
                    }
                    entry.message.validate()?;
                    previous = Some(entry.ordinal);
                }
                Ok(())
            }
            _ => Err("source response kind changed".into())
        }
    }
}
impl From<crate::TextChunk> for SourceChunk {
    fn from(chunk: crate::TextChunk) -> Self {
        Self::Text { chunk }
    }
}
