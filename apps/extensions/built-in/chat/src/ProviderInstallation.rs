use nanika_platform::ResolvedExecutable;

use crate::{Provider, ProviderDetection};

/// In-memory discovery only. Detection does not establish authentication or conversation readiness.
#[derive(Debug)]
pub struct ProviderInstallation {
    pub provider: Provider,
    pub executable: Option<ResolvedExecutable>,
    pub detection: ProviderDetection
}
