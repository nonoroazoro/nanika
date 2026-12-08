/// Background script discovery events sent to the script extension runtime loop.
pub(crate) enum ScriptEvent {
    CatalogUpdated {
        entry_ids: Vec<String>
    },
    ScanFinished {
        request_id: Option<String>,
        result: Result<(), String>
    }
}
