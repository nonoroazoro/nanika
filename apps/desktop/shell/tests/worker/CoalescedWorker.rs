use std::sync::mpsc;
use std::time::Duration;

use super::{CoalescedMode, CoalescedWorker};

#[test]
fn join_active_coalesces_concurrent_opens_and_allows_subsequent_opens() {
    let (started, starts) = mpsc::channel();
    let (release, releases) = mpsc::channel();
    let worker = CoalescedWorker::spawn("test-join", CoalescedMode::JoinActive, move || {
        let _ = started.send(());
        let _ = releases.recv();
    })
    .unwrap();
    worker.wake();
    let first = starts.recv_timeout(Duration::from_secs(3));
    for _ in 0..100 {
        worker.wake();
    }
    let overlapped = starts.try_recv().is_ok();
    let _ = release.send(());
    let extra = starts.recv_timeout(Duration::from_millis(50));
    worker.wake();
    let second = starts.recv_timeout(Duration::from_secs(3));
    let _ = release.send(());
    drop(release);
    drop(worker);
    assert!(first.is_ok());
    assert!(!overlapped, "opens must not overlap active discovery");
    assert!(
        matches!(extra, Err(mpsc::RecvTimeoutError::Timeout)),
        "reopens share the active scan without queuing another"
    );
    assert!(second.is_ok(), "an open after completion starts a new scan");
}

#[test]
fn idle_worker_does_not_run_and_shutdown_closes_it() {
    let (started, starts) = mpsc::channel();
    let worker = CoalescedWorker::spawn("test-idle", CoalescedMode::JoinActive, move || {
        let _ = started.send(());
    })
    .unwrap();
    let idle = starts.recv_timeout(Duration::from_millis(50));
    drop(worker);
    assert!(matches!(idle, Err(mpsc::RecvTimeoutError::Timeout)));
    assert!(matches!(starts.recv(), Err(mpsc::RecvError)));
}

#[test]
fn follow_up_coalesces_notifications_during_active_run_to_one_pass() {
    let (started, reads) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let worker = CoalescedWorker::spawn("test-followup", CoalescedMode::FollowUp, move || {
        started.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
    })
    .unwrap();
    assert!(reads.recv_timeout(Duration::from_millis(30)).is_err());
    worker.wake();
    reads.recv_timeout(Duration::from_secs(1)).unwrap();
    for _ in 0..100 {
        worker.wake();
    }
    release.send(()).unwrap();
    reads.recv_timeout(Duration::from_secs(1)).unwrap();
    release.send(()).unwrap();
    assert!(reads.recv_timeout(Duration::from_millis(30)).is_err());
    drop(worker);
    assert!(reads.recv().is_err());
}

#[test]
fn shutdown_discards_unstarted_follow_up_and_joins_active_run() {
    let (started, reads) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let worker = CoalescedWorker::spawn("test-shutdown", CoalescedMode::FollowUp, move || {
        started.send(()).unwrap();
        wait.recv_timeout(Duration::from_secs(3)).unwrap();
    })
    .unwrap();
    worker.wake();
    reads.recv_timeout(Duration::from_secs(1)).unwrap();
    worker.wake();
    let (done, completion) = mpsc::channel();
    let shutdown = std::thread::spawn(move || {
        drop(worker);
        done.send(()).unwrap();
    });
    assert!(completion.recv_timeout(Duration::from_millis(30)).is_err());
    release.send(()).unwrap();
    completion.recv_timeout(Duration::from_secs(1)).unwrap();
    shutdown.join().unwrap();
    assert!(reads.recv().is_err());
}

#[test]
fn join_active_resets_busy_on_panic_and_disallows_raw_wake_sender() {
    let worker = CoalescedWorker::spawn("test-panic", CoalescedMode::JoinActive, || {
        panic!("simulated worker failure");
    })
    .unwrap();
    assert!(worker.wake_sender().is_none());
    worker.wake();
    // After the thread panics, `_busy` must reset so subsequent wakes do not stay suppressed.
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    while worker._busy.load(std::sync::atomic::Ordering::Acquire) {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    worker.wake();
    assert!(!worker._busy.load(std::sync::atomic::Ordering::Acquire));

    let followup =
        CoalescedWorker::spawn("test-followup-sender", CoalescedMode::FollowUp, || {}).unwrap();
    assert!(followup.wake_sender().is_some());
}
