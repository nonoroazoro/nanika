/// A bounded image URI resolved by its provider, never an arbitrary GUI filesystem path.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MessageAttachment {
    pub label: String,
    pub source: String
}
