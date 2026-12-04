#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProviderMode {
    pub id: String,
    pub name: String,
    pub description: Option<String>
}
impl ProviderMode {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: None
        }
    }
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}
