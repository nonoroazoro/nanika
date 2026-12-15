use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalFileAction {
    Open(PathBuf),
    Reveal(PathBuf)
}
