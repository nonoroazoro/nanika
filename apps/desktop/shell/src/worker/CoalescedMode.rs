/// Coalescing policy for wakes arriving while a worker pass is already running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoalescedMode {
    /// Requesters arriving during an active run share that run without queuing a follow-up.
    JoinActive,
    /// Wakes arriving during an active run coalesce into at most one follow-up pass.
    FollowUp
}
