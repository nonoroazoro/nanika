use nanika_platform::ResolvedExecutable;
use std::path::PathBuf;

use crate::{Provider, ProviderDetection};

/// In-memory discovery only. Detection does not establish authentication or conversation readiness.
#[derive(Debug)]
pub struct ProviderInstallation {
    pub provider: Provider,
    pub executable: Option<ResolvedExecutable>,
    pub configured_path: Option<PathBuf>,
    pub detection: ProviderDetection
}
