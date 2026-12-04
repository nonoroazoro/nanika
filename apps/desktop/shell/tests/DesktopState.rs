use super::_prepare_quit;
use std::sync::{
    RwLock,
    atomic::{AtomicBool, Ordering},
    mpsc
};
use std::time::Duration;

#[test]
fn quit_waits_for_admitted_operations_and_holds_new_admission_until_the_decision() {
    let operations = RwLock::new(());
    let approved = AtomicBool::new(false);
    let admitted = operations.read().unwrap();
    let (inspected, inspection) = mpsc::channel();
    let (decide, decision) = mpsc::channel();
    std::thread::scope(|scope| {
        let operation_barrier = &operations;
        let quit_approved = &approved;
        let quit = scope.spawn(move || {
            _prepare_quit(
                operation_barrier,
                quit_approved,
                || {
                    inspected.send(()).unwrap();
                    true
                },
                || decision.recv().unwrap()
            )
        });
        assert!(inspection.recv_timeout(Duration::from_millis(50)).is_err());
        drop(admitted);
        inspection.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(operations.try_read().is_err());
        assert!(!approved.load(Ordering::Acquire));
        decide.send(true).unwrap();
        assert!(quit.join().unwrap());
    });
    assert!(approved.load(Ordering::Acquire));
}

#[test]
fn declining_quit_reopens_admission_and_idle_exit_never_prompts() {
    let operations = RwLock::new(());
    let approved = AtomicBool::new(false);
    assert!(!_prepare_quit(&operations, &approved, || true, || false));
    assert!(!approved.load(Ordering::Acquire));
    drop(operations.try_read().unwrap());
    assert!(_prepare_quit(
        &operations,
        &approved,
        || false,
        || panic!("idle exit must not prompt")
    ));
    assert!(approved.load(Ordering::Acquire));
}
