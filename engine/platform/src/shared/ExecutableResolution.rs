use crate::ResolvedExecutable;

#[derive(Debug, Default)]
pub struct ExecutableResolution {
    pub installations: Vec<ResolvedExecutable>,
    /// Discovery failures are separate from missing installations and readiness.
    pub diagnostics: Vec<String>
}
