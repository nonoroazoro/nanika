use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use super::{SettingsApplications, SettingsEvent};

pub(crate) enum SettingsDelivery {
    Wake,
    Shutdown
}

/// Dedicated delivery worker for Settings lifecycle, localization, and application updates.
///
/// Always releases the applications lock before calling `Channel::send`.
pub(crate) fn run_delivery(
    runtime: &Mutex<Option<std::sync::Arc<nanika_host::RuntimeService>>>,
    applications: &Mutex<SettingsApplications>,
    wakes: Receiver<SettingsDelivery>
) {
    while let Ok(event) = wakes.recv() {
        if matches!(event, SettingsDelivery::Shutdown) {
            break;
        }
        let runtime = runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let lifecycle = runtime.as_ref().and_then(|runtime| {
            let mut settings = applications
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            settings.refresh_lifecycle(runtime);
            settings.next_lifecycle()
        });
        deliver(
            applications,
            lifecycle,
            "settings lifecycle delivery failed"
        );
        let localized = applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .next_localization();
        deliver(
            applications,
            localized,
            "settings localization delivery failed"
        );
    }
}

pub(crate) fn deliver(
    applications: &Mutex<SettingsApplications>,
    delivery: Option<(tauri::ipc::Channel<SettingsEvent>, SettingsEvent)>,
    failure_context: &str
) {
    let Some((channel, event)) = delivery else {
        return;
    };
    let channel_id = channel.id();
    if let Err(error) = channel.send(event) {
        tracing::error!(%error, "{failure_context}");
        applications
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .disconnect(channel_id);
    }
}
