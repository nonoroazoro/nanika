use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum TranscriptRead {
    Index {
        source: crate::TranscriptSource,
        offset: usize,
        since: u64
    },
    Text {
        source: crate::TranscriptSource,
        read: crate::TextRead
    }
}

impl TranscriptRead {
    pub fn source(&self) -> &crate::TranscriptSource {
        match self {
            Self::Index { source, .. } | Self::Text { source, .. } => source
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        self.source().validate()?;
        match self {
            Self::Index {
                source,
                offset,
                since
            } if *offset > source.count || *since > source.revision => {
                Err("transcript index request is outside its source".into())
            }
            Self::Text { read, .. } => read.validate(),
            _ => Ok(())
        }
    }
}
