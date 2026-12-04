use serde::{Deserialize, Serialize};

/// Session-scoped, monotonic index checkpoint. A read may include newer record revisions;
/// consumers apply subsequent deltas from this checkpoint before declaring themselves current.
/// Existing ordinals never move within an identity. Reordered/replaced history requires a new identity.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TranscriptSource {
    pub id: String,
    pub revision: u64,
    pub count: usize
}

impl TranscriptSource {
    pub fn validate(&self) -> Result<(), String> {
        crate::view::validate_id("transcript identity", &self.id)?;
        if self.revision == 0
            || self.revision > 9_007_199_254_740_991
            || self.count > 9_007_199_254_740_991
        {
            return Err("invalid transcript revision or count".into());
        }
        Ok(())
    }
}
