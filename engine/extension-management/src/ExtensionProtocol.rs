use serde::{Deserialize, Serialize};

use crate::extension_protocol_wire::ExtensionProtocolWire;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "protocol",
    rename_all = "camelCase",
    try_from = "ExtensionProtocolWire"
)]
pub enum ExtensionProtocol {
    Nanika {
        #[serde(rename = "protocolVersion")]
        protocol_version: u32
    }
}

impl ExtensionProtocol {
    pub fn validate(self) -> Result<(), String> {
        match self {
            Self::Nanika {
                protocol_version: 1
            } => Ok(()),
            Self::Nanika { protocol_version } => Err(format!(
                "unsupported Nanika extension protocol version: {protocol_version}"
            ))
        }
    }
}

impl TryFrom<ExtensionProtocolWire> for ExtensionProtocol {
    type Error = String;

    fn try_from(wire: ExtensionProtocolWire) -> Result<Self, Self::Error> {
        match wire.protocol.as_str() {
            "nanika" => Ok(Self::Nanika { protocol_version: wire.protocol_version }),
            "acp" => Err("ACP extension manifests are obsolete; migrate the extension to the Nanika protocol. ACP agent connections belong to the Chat extension.".to_owned()),
            _ => Err(format!("unsupported extension protocol: {}", wire.protocol))
        }
    }
}
