use super::AgentProcess;
use std::process::Command;

#[test]
fn close_reaps_running_descendants_and_is_idempotent() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 30 & wait"]);
    let mut owned = AgentProcess::spawn(command).unwrap();
    owned.close().unwrap();
    assert!(owned._child.try_status().unwrap().is_some());
    assert!(owned._tree.is_empty(owned._child.id()).unwrap());
    owned.close().unwrap();
}

#[test]
fn natural_leader_exit_does_not_release_descendants() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 30 & exit 0"]);
    let mut owned = AgentProcess::spawn(command).unwrap();
    futures_lite::future::block_on(owned._child.status()).unwrap();
    owned.close().unwrap();
    assert!(owned._tree.is_empty(owned._child.id()).unwrap());
}

#[test]
fn stdio_transfers_once_without_releasing_process_ownership() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 30"]);
    let mut owned = AgentProcess::spawn(command).unwrap();
    let pipes = owned.take_stdio().unwrap();
    assert!(owned.take_stdio().is_err());
    assert!(owned._child.try_status().unwrap().is_none());
    drop(pipes);
    owned.close().unwrap();
    assert!(owned._tree.is_empty(owned._child.id()).unwrap());
}

#[test]
fn apply_proxy_sets_proxy_variables_and_preserves_custom_no_proxy_entries() {
    let mut command = Command::new("/bin/sh");
    command.env("NO_PROXY", "corp.internal, localhost");
    command.env("no_proxy", "127.0.0.1, other.local");
    AgentProcess::apply_proxy(&mut command, Some("http://127.0.0.1:8888"));
    let envs: std::collections::BTreeMap<_, _> = command
        .get_envs()
        .filter_map(|(k, v)| {
            Some((
                k.to_string_lossy().into_owned(),
                v?.to_string_lossy().into_owned()
            ))
        })
        .collect();
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy"
    ] {
        assert_eq!(
            envs.get(key).map(String::as_str),
            Some("http://127.0.0.1:8888"),
            "missing {key}"
        );
    }
    for key in ["NO_PROXY", "no_proxy"] {
        let items: Vec<&str> = envs
            .get(key)
            .map(|value| value.split(',').collect())
            .expect("NO_PROXY variable missing");
        for required in [
            "localhost",
            "127.0.0.1",
            "::1",
            "corp.internal",
            "other.local"
        ] {
            assert!(
                items.contains(&required),
                "{key} missing {required}: {items:?}"
            );
            assert_eq!(
                items.iter().filter(|entry| **entry == required).count(),
                1,
                "{key} duplicated {required}: {items:?}"
            );
        }
    }
}

#[test]
fn captures_bounded_stderr_tail_without_deadlock() {
    let mut command = Command::new("/bin/sh");
    command.args([
        "-c",
        "printf 'fatal: authentication required\\n' >&2; exit 1"
    ]);
    let mut owned = AgentProcess::spawn(command).unwrap();
    futures_lite::future::block_on(owned._child.status()).unwrap();
    owned.close().unwrap();
    assert!(owned.stderr_tail().contains("authentication required"));
}

#[test]
fn close_returns_quickly_when_detached_grandchild_keeps_stderr_open() {
    let mut command = Command::new("/usr/bin/perl");
    command.args([
        "-MPOSIX",
        "-e",
        "if (fork() == 0) { POSIX::setsid(); select(undef, undef, undef, 0.5); exit 0 } exit 0"
    ]);
    let mut owned = AgentProcess::spawn(command).unwrap();
    futures_lite::future::block_on(owned._child.status()).unwrap();
    let started = std::time::Instant::now();
    owned.close().unwrap();
    assert!(
        started.elapsed() < std::time::Duration::from_millis(300),
        "close waited {:?}",
        started.elapsed()
    );
}
