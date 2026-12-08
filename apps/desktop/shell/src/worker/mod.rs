#[path = "CoalescedMode.rs"]
mod coalesced_mode;
#[path = "CoalescedWorker.rs"]
mod coalesced_worker;

pub(crate) use coalesced_mode::CoalescedMode;
pub(crate) use coalesced_worker::CoalescedWorker;
