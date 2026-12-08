/// Result of explicitly repairing an interrupted extension package transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageRepairOutcome {
    NothingToRepair,
    RolledBack,
    CompletedCommitted
}
