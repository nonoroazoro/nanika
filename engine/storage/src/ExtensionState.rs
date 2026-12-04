/// One complete extension-owned document. Revision zero denotes absent state.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionState {
    pub schema_version: u32,
    pub revision: u64,
    pub value: serde_json::Value
}
