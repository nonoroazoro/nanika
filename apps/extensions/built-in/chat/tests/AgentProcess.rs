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
