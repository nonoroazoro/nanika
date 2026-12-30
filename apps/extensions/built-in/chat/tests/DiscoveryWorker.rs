use super::DiscoveryWorker;
use crate::chat_event::ChatEvent;
use nanika_extension_chat::{ChatConfig, Provider, ProviderDetection, ProviderSettings};
use nanika_platform::ExecutableResolver;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[path = "support/DiscoveryFixture.rs"]
mod fixture;

#[test]
fn superseding_an_active_probe_publishes_only_the_latest_configuration() {
    let fixture = fixture::DiscoveryFixture::new();
    let path = fixture.executable("slow-codex", "codex-cli 1.2.3", "");
    std::fs::write(
        &path,
        "#!/bin/sh\nprintf started > started\n/bin/sleep 20\nprintf 'codex-cli 1.2.3\\n'\n"
    )
    .unwrap();
    let (send, receive) = nanika_extension_sdk::event_channel(8);
    let mut worker = DiscoveryWorker::start(_resolver(&fixture), send).unwrap();
    let mut config = _disabled();
    config.providers[0].enabled = true;
    config.providers[0].executable = Some(path);
    worker.request(config).unwrap();
    _wait(|| fixture.root.join("started").exists());
    let latest = worker.request(_disabled()).unwrap();
    match receive.recv_timeout(Duration::from_secs(8)).unwrap() {
        ChatEvent::Discovered { ticket, result } => {
            assert_eq!(ticket, latest);
            let results = result.unwrap();
            assert_eq!(results.len(), Provider::ALL.len());
            assert!(
                results
                    .iter()
                    .all(|item| item.detection == ProviderDetection::Disabled)
            );
        }
        _ => panic!("worker must publish discovery only")
    }
    assert!(receive.try_recv().is_err());
    drop(receive);
    drop(worker);
    // Reuse the fixture's public discovery path to verify it remains available after cancellation.
    assert_eq!(
        fixture
            .discovery()
            .scan(&_disabled(), || false)
            .unwrap()
            .len(),
        Provider::ALL.len()
    );
}

#[test]
fn shutdown_releases_a_worker_waiting_to_publish_into_a_full_inbox() {
    let fixture = fixture::DiscoveryFixture::new();
    let (send, receive) = nanika_extension_sdk::event_channel(0);
    let mut worker = DiscoveryWorker::start(_resolver(&fixture), send).unwrap();
    worker.request(_disabled()).unwrap();
    _wait(|| worker._queue.0.lock().unwrap().next.is_none());
    drop(receive);
    let (done, completed) = mpsc::channel();
    std::thread::spawn(move || {
        drop(worker);
        done.send(()).unwrap();
    });
    completed.recv_timeout(Duration::from_secs(8)).unwrap();
}

fn _disabled() -> ChatConfig {
    ChatConfig {
        directory: None,
        invalid_proxies: Vec::new(),
        proxy: None,
        providers: Provider::ALL
            .into_iter()
            .map(|provider| ProviderSettings {
                provider,
                enabled: false,
                executable: None,
                proxy: None
            })
            .collect()
    }
}

fn _resolver(fixture: &fixture::DiscoveryFixture) -> ExecutableResolver {
    ExecutableResolver {
        home: fixture.root.clone(),
        shell: None,
        search_path: fixture.root.as_os_str().to_owned(),
        path_extensions: "".into()
    }
}

fn _wait(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "worker did not reach the expected state"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
