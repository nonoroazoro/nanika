/// A completion acknowledged by the host's durable extension-state owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStateChange {
    Loaded,
    Saved
}
