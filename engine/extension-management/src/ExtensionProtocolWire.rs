use serde::Deserialize;

/// Deserialization boundary retaining diagnostics for removed wire protocols.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExtensionProtocolWire {
    pub(crate) protocol: String,
    pub(crate) protocol_version: u32
}
