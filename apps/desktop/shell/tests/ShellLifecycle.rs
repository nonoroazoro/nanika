use std::sync::{Arc, mpsc};
use std::time::Duration;

use crate::{OperationGuard, OperationKind, ShellLifecycle};

#[test]
fn slow_in_flight_operation_does_not_block_quit_confirmation_or_disable() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let slow_guard = OperationGuard::acquire(&lifecycle, OperationKind::ViewInteraction).unwrap();
    let other_disable =
        OperationGuard::acquire(&lifecycle, OperationKind::ExtensionLifecycle).unwrap();
    assert!(lifecycle.has_in_flight_work());
    drop(other_disable);
    assert!(lifecycle.has_in_flight_work());

    let (prompted_tx, prompted_rx) = mpsc::channel();
    let (decide_tx, decide_rx) = mpsc::channel();
    let lifecycle_quit = Arc::clone(&lifecycle);
    let quit_thread = std::thread::spawn(move || {
        lifecycle_quit.prepare_quit(
            || false,
            || {
                prompted_tx.send(()).unwrap();
                decide_rx.recv().unwrap()
            }
        )
    });

    // Quit confirmation begins immediately even while slow_guard is still held.
    prompted_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(lifecycle.is_stopping());
    assert!(!lifecycle.is_shutting_down());
    assert!(
        matches!(
            OperationGuard::acquire(&lifecycle, OperationKind::QuerySubmission),
            Err(nanika_host::OperationError::Host {
                code: nanika_host::OperationErrorCode::OperationPending,
                ..
            })
        ),
        "new admissions must report OperationPending while quit confirmation is open"
    );

    decide_tx.send(false).unwrap();
    assert!(!quit_thread.join().unwrap());
    assert!(!lifecycle.is_stopping());
    // Declining quit restores Running even if slow_guard is still alive.
    let resumed = OperationGuard::acquire(&lifecycle, OperationKind::ExtensionLifecycle).unwrap();
    drop(resumed);
    drop(slow_guard);
    assert!(!lifecycle.has_in_flight_work());
}

#[test]
fn idle_exit_never_prompts_and_shutdown_is_idempotent() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let read = OperationGuard::acquire(&lifecycle, OperationKind::TextRead).unwrap();
    assert!(!lifecycle.has_in_flight_work());
    drop(read);
    assert!(lifecycle.prepare_quit(|| false, || panic!("idle exit must not prompt")));
    assert!(lifecycle.is_shutting_down());
    assert!(matches!(
        OperationGuard::acquire(&lifecycle, OperationKind::QuerySubmission),
        Err(nanika_host::OperationError::Host {
            code: nanika_host::OperationErrorCode::ApplicationShuttingDown,
            ..
        })
    ));
    assert!(lifecycle.begin_shutdown());
    assert!(!lifecycle.begin_shutdown());
    assert!(!lifecycle.is_shutdown_complete());
    lifecycle.mark_shutdown_complete();
    assert!(lifecycle.is_shutdown_complete());
    assert!(!lifecycle.begin_shutdown());
}

#[test]
fn concurrent_prepare_quit_shares_single_confirmation_without_reprompting() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let work = OperationGuard::acquire(&lifecycle, OperationKind::ConfigurationSave).unwrap();
    let (prompted_tx, prompted_rx) = mpsc::channel();
    let (decide_tx, decide_rx) = mpsc::channel();
    let confirm_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    let first_lifecycle = Arc::clone(&lifecycle);
    let first_count = Arc::clone(&confirm_count);
    let first = std::thread::spawn(move || {
        first_lifecycle.prepare_quit(
            || false,
            || {
                first_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                prompted_tx.send(()).unwrap();
                decide_rx.recv().unwrap()
            }
        )
    });

    prompted_rx.recv_timeout(Duration::from_secs(1)).unwrap();

    let second_lifecycle = Arc::clone(&lifecycle);
    let second_count = Arc::clone(&confirm_count);
    let second = std::thread::spawn(move || {
        second_lifecycle.prepare_quit(
            || panic!("waiter must reuse active confirmation"),
            || {
                second_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                false
            }
        )
    });

    std::thread::sleep(Duration::from_millis(20));
    decide_tx.send(false).unwrap();
    assert!(!first.join().unwrap());
    assert!(!second.join().unwrap());
    assert_eq!(confirm_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(work);
}

#[test]
fn exit_gate_recovers_from_unwind_and_blocks_concurrent_attempts() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    assert!(lifecycle.try_begin_exit());
    assert!(!lifecycle.try_begin_exit());
    let panic_lifecycle = Arc::clone(&lifecycle);
    let _ = std::panic::catch_unwind(move || {
        panic_lifecycle.prepare_quit(|| true, || panic!("simulated quit confirm panic"));
    });
    lifecycle.finish_exit();
    assert!(!lifecycle.is_stopping());
    assert!(lifecycle.try_begin_exit());
}

#[test]
fn wait_shutdown_complete_blocks_losers_until_winner_finishes() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    assert!(lifecycle.begin_shutdown());
    assert!(!lifecycle.begin_shutdown());

    let waiter_lifecycle = Arc::clone(&lifecycle);
    let (done_tx, done_rx) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        waiter_lifecycle.wait_shutdown_complete();
        done_tx.send(()).unwrap();
    });

    assert!(done_rx.recv_timeout(Duration::from_millis(30)).is_err());
    lifecycle.mark_shutdown_complete();
    done_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    waiter.join().unwrap();
}

#[test]
fn startup_read_does_not_count_as_active_work_for_quit_confirmation() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let read_guard = OperationGuard::acquire(&lifecycle, OperationKind::StartupRead).unwrap();
    assert!(!lifecycle.has_in_flight_work());
    assert!(lifecycle.prepare_quit(|| false, || panic!("StartupRead must not prompt quit")));
    drop(read_guard);

    let write_lifecycle = Arc::new(ShellLifecycle::default());
    let write_guard =
        OperationGuard::acquire(&write_lifecycle, OperationKind::StartupWrite).unwrap();
    assert!(write_lifecycle.has_in_flight_work());
    drop(write_guard);
}

#[test]
fn run_shutdown_marks_complete_and_wakes_waiters_even_on_panic() {
    let lifecycle = Arc::new(ShellLifecycle::default());
    let winner = Arc::clone(&lifecycle);
    let waiter_lifecycle = Arc::clone(&lifecycle);
    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        ready_tx.send(()).unwrap();
        waiter_lifecycle.wait_shutdown_complete();
        done_tx.send(()).unwrap();
    });
    ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        winner.run_shutdown(|| panic!("simulated shutdown failure"));
    }));
    assert!(result.is_err());
    assert!(lifecycle.is_shutdown_complete());
    done_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    waiter.join().unwrap();
}
