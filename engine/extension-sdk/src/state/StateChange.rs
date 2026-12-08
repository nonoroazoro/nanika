/// Event reported when a host state read or replace completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateChange {
    Loaded,
    Saved
}
