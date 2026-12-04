#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHistoryEntry {
    pub session_id: String,
    pub cwd: std::path::PathBuf,
    pub title: Option<String>
}
