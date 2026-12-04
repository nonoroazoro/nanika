use serde::{Deserialize, Serialize};

/// Both read kinds share the existing independent, bounded source delivery lane.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "read", rename_all = "camelCase")]
pub enum SourceRead {
    Text(crate::TextRead),
    Transcript(crate::TranscriptRead)
}
impl SourceRead {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Text(read) => read.validate(),
            Self::Transcript(read) => read.validate()
        }
    }
}
impl From<crate::TextRead> for SourceRead {
    fn from(read: crate::TextRead) -> Self {
        Self::Text(read)
    }
}
