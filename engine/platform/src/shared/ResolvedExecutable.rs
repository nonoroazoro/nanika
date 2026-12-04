use crate::ExecutableCandidate;
use std::ffi::OsString;

/// Preserve the launch spelling and environment selected during discovery.
#[derive(Debug, Clone)]
pub struct ResolvedExecutable {
    pub candidate: ExecutableCandidate,
    pub search_path: OsString
}
