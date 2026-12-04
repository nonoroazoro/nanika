#![cfg(target_os = "macos")]

use nanika_platform::ProcessProbe;
use std::{io::ErrorKind, process::Command, time::Duration};

fn _shell(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    command
}

#[test]
fn captures_exit_status_and_both_streams() {
    let output = ProcessProbe::run(
        _shell("printf out; printf err >&2; exit 7"),
        Duration::from_secs(2),
        || false
    )
    .unwrap();
    assert_eq!(output.status.code(), Some(7), "{output:?}");
    assert_eq!(output.stdout, b"out");
    assert_eq!(output.stderr, b"err");
}

#[test]
fn bounds_flooding_and_cleans_up_descendants_on_timeout() {
    let error = ProcessProbe::run(
        _shell("while :; do printf '0123456789'; done"),
        Duration::from_secs(2),
        || false
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    let error = ProcessProbe::run(
        _shell("sleep 30 & exit 0"),
        Duration::from_millis(50),
        || false
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
}

#[test]
fn cancellation_is_checked_before_and_during_execution() {
    assert_eq!(
        ProcessProbe::run(Command::new("/nonexistent"), Duration::from_secs(1), || {
            true
        })
        .unwrap_err()
        .kind(),
        ErrorKind::Interrupted
    );
    let started = std::time::Instant::now();
    let error = ProcessProbe::run(_shell("sleep 30"), Duration::from_secs(2), || {
        started.elapsed() > Duration::from_millis(40)
    })
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Interrupted);
}

#[test]
fn concurrent_probe_owners_preserve_independent_status_and_output() {
    let workers: Vec<_> = (0..12)
        .map(|index| {
            std::thread::spawn(move || {
                let output = ProcessProbe::run(
                    _shell(&format!("printf 'probe-{index}'; exit 7")),
                    Duration::from_secs(2),
                    || false
                )
                .unwrap();
                assert_eq!(output.status.code(), Some(7), "{output:?}");
                assert_eq!(output.stdout, format!("probe-{index}").as_bytes());
                assert!(output.stderr.is_empty());
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
}
