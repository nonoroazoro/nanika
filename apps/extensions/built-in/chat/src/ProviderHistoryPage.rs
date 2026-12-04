#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHistoryPage {
    pub sessions: Vec<crate::ProviderHistoryEntry>,
    pub next_cursor: Option<String>
}
impl ProviderHistoryPage {
    pub fn new(sessions: Vec<crate::ProviderHistoryEntry>) -> Self {
        Self {
            sessions,
            next_cursor: None
        }
    }
}
