/// An authoritative provider terminal outcome. Failures use the event's Result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderTurnOutcome {
    Completed,
    Cancelled
}
