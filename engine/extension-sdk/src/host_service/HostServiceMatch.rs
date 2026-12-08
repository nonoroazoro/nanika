use nanika_protocol::HostServiceResponse;

/// Correlated host service response and caller-supplied context.
#[derive(Debug, Clone, PartialEq)]
pub struct HostServiceMatch<T> {
    pub parent_request_id: String,
    pub generation: u64,
    pub response: HostServiceResponse,
    pub context: T
}
