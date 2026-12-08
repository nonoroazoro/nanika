use crate::ScanReport;

/// Discovery completion, progress and incremental catalog updates emitted to the runtime loop.
#[derive(Debug)]
pub enum DiscoveryEvent {
    CatalogUpdated {
        entry_ids: Vec<String>
    },
    ScanProgress {
        request_id: String,
        progress: nanika_protocol::OperationProgress
    },
    ScanFinished {
        request_id: Option<String>,
        response_generation: u64,
        result: Result<ScanReport, String>
    }
}
