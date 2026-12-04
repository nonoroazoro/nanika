#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProviderChoice {
    pub value: String,
    pub name: String
}
