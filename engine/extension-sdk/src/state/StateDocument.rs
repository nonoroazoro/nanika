use crate::StateReconcile;

/// Extension-owned state schema persisted through host `StateRequest` / `StateResponse`.
pub trait StateDocument: Sized {
    type Patch;

    /// Returns whether this document reader supports decoding `schema_version`.
    fn supports_schema_version(schema_version: u32) -> bool {
        schema_version == 1
    }

    /// Decodes a JSON document of `schema_version` returned by the host.
    fn decode(schema_version: u32, value: serde_json::Value) -> Result<Self, String>;

    /// Encodes the document with an optional pending patch merged on top.
    fn encode(&self, pending: Option<&Self::Patch>) -> serde_json::Value;

    /// Applies an acknowledged patch to the local document copy.
    fn apply_patch(&mut self, patch: Self::Patch);

    /// Merges a queued follow-up patch into an existing queued patch while a request is in flight.
    fn merge_patches(existing: &mut Self::Patch, incoming: Self::Patch);

    /// Reconciles local intent against a freshly read remote state after a conflict or retry.
    fn reconcile(&self, remote: &Self, pending: &Self::Patch) -> Result<StateReconcile, String>;
}
