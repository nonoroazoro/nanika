/// Provider-owned selectable model configuration, with opaque native values.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSelect {
    pub id: String,
    pub current_value: String,
    pub options: Vec<crate::ProviderChoice>
}
