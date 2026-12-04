#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModes {
    pub current_mode_id: String,
    pub available_modes: Vec<crate::ProviderMode>
}
impl ProviderModes {
    pub fn new(
        current_mode_id: impl Into<String>,
        available_modes: Vec<crate::ProviderMode>
    ) -> Self {
        Self {
            current_mode_id: current_mode_id.into(),
            available_modes
        }
    }
}
