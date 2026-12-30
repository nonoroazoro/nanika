use std::collections::{BTreeMap, VecDeque};
use tauri::ipc::Channel;

use super::{
    ExtensionLifecycle, SettingsApplicationUpdate, SettingsEvent, SettingsSaveResult,
    SettingsSearchCatalog
};

/// Retains operation facts separately from bounded, replaceable progress delivery.
#[derive(Default)]
pub(crate) struct SettingsApplications {
    pub(crate) search: std::sync::Arc<SettingsSearchCatalog>,
    pub(crate) session_id: u64,
    pub(crate) localization: nanika_localization::LocalizationSnapshot,
    _localization_in_flight: Option<u64>,
    _localization_sent: u64,
    pub(crate) lifecycle_revision: u64,
    pub(crate) lifecycle: Vec<ExtensionLifecycle>,
    pub(crate) latest: BTreeMap<String, SettingsApplicationUpdate>,
    pub(crate) updates: Option<Channel<SettingsEvent>>,
    pending: VecDeque<SettingsApplicationUpdate>,
    in_flight: Option<u64>,
    next_delivery_id: u64,
    _configuration_revision: u64,
    _lifecycle_in_flight: Option<u64>,
    _lifecycle_sent: u64
}

impl SettingsApplications {
    pub(crate) fn refresh_lifecycle(&mut self, runtime: &nanika_host::RuntimeService) -> bool {
        let infos = runtime.extension_info();
        let configuration_revision = runtime.configuration_revision();
        // Search wakes do not imply configuration changes. Large saved values are
        // copied only when their revision or an instance's lifecycle changes.
        if self._configuration_revision == configuration_revision
            && self
                .lifecycle
                .iter()
                .map(|entry| &entry.info)
                .eq(infos.iter())
        {
            return false;
        }
        self._configuration_revision = configuration_revision;
        let mut configurations = runtime
            .extension_configurations()
            .into_iter()
            .map(|configuration| (configuration.extension_id.clone(), configuration))
            .collect::<BTreeMap<_, _>>();
        let mut commands = runtime.extension_commands();
        let current = infos
            .into_iter()
            .map(|info| ExtensionLifecycle {
                icon_url: crate::resource_protocol::package_icon_url(
                    &info.id,
                    &info.icon,
                    info.icon_hash.as_deref()
                ),
                configuration: configurations.remove(&info.id),
                commands: commands.remove(&info.id).unwrap_or_default(),
                info
            })
            .collect::<Vec<_>>();
        if self.lifecycle == current {
            return false;
        }
        self.search = std::sync::Arc::new(SettingsSearchCatalog::new(&current));
        self.lifecycle = current;
        self.lifecycle_revision += 1;
        true
    }

    pub(crate) fn subscribe(&mut self, session_id: u64, channel: Channel<SettingsEvent>) {
        self.session_id = session_id;
        self._localization_in_flight = None;
        self._localization_sent = 0;
        self.updates = Some(channel);
        self.in_flight = None;
        self._lifecycle_in_flight = None;
        self._lifecycle_sent = 0;
        self.pending.clear();
        // Never reuse receipt IDs across WebViews. Their delayed acknowledgements
        // must not release a newer session's slot.
    }

    pub(crate) fn record(
        &mut self,
        update: SettingsApplicationUpdate
    ) -> Option<(Channel<SettingsEvent>, SettingsEvent)> {
        if self
            .latest
            .get(&update.extension_id)
            .is_some_and(|current| {
                current.request_id > update.request_id
                    || (current.request_id == update.request_id
                        && (!matches!(current.result, SettingsSaveResult::Running { .. })
                            || matches!(
                                (&current.result, &update.result),
                                (
                                    SettingsSaveResult::Running { progress: Some(_) },
                                    SettingsSaveResult::Running { progress: None }
                                )
                            )))
            })
        {
            return None;
        }
        self.latest
            .insert(update.extension_id.clone(), update.clone());
        let channel = self.updates.clone()?;
        if matches!(
            update.result,
            SettingsSaveResult::Running { progress: Some(_) }
        ) {
            if let Some(pending) = self
                .pending
                .iter_mut()
                .find(|pending| pending.extension_id == update.extension_id)
            {
                *pending = update;
            } else {
                self.pending.push_back(update);
            }
            self._next_progress()
        } else {
            // Terminal results bypass progress receipts and cannot be replaced by
            // an undelivered presentation update.
            self.pending
                .retain(|pending| pending.extension_id != update.extension_id);
            Some((
                channel,
                SettingsEvent::Application {
                    update,
                    delivery_id: None
                }
            ))
        }
    }

    pub(crate) fn acknowledge(
        &mut self,
        delivery_id: u64
    ) -> Option<(Channel<SettingsEvent>, SettingsEvent)> {
        if self._localization_in_flight == Some(delivery_id) {
            self._localization_in_flight = None;
            return self.next_localization();
        }
        if self._lifecycle_in_flight == Some(delivery_id) {
            self._lifecycle_in_flight = None;
            return self.next_lifecycle();
        }
        if self.in_flight != Some(delivery_id) {
            return None;
        }
        self.in_flight = None;
        self._next_progress()
    }

    /// One delivered snapshot and one authoritative latest value bound lifecycle traffic.
    pub(crate) fn next_lifecycle(&mut self) -> Option<(Channel<SettingsEvent>, SettingsEvent)> {
        if self._lifecycle_in_flight.is_some() || self._lifecycle_sent == self.lifecycle_revision {
            return None;
        }
        let channel = self.updates.clone()?;
        self.next_delivery_id += 1;
        self._lifecycle_in_flight = Some(self.next_delivery_id);
        self._lifecycle_sent = self.lifecycle_revision;
        Some((
            channel,
            SettingsEvent::Lifecycle {
                delivery_id: self.next_delivery_id,
                revision: self.lifecycle_revision,
                extensions: self.lifecycle.clone()
            }
        ))
    }

    /// Coalesce presentation changes independently of accepted configuration work.
    pub(crate) fn next_localization(&mut self) -> Option<(Channel<SettingsEvent>, SettingsEvent)> {
        if self._localization_in_flight.is_some()
            || self._localization_sent == self.localization.revision
        {
            return None;
        }
        let channel = self.updates.clone()?;
        self.next_delivery_id += 1;
        self._localization_in_flight = Some(self.next_delivery_id);
        self._localization_sent = self.localization.revision;
        Some((
            channel,
            SettingsEvent::Localization {
                session_id: self.session_id,
                delivery_id: self.next_delivery_id,
                localization: self.localization
            }
        ))
    }

    pub(crate) fn disconnect(&mut self, channel_id: u32) {
        if self
            .updates
            .as_ref()
            .is_some_and(|channel| channel.id() == channel_id)
        {
            self.updates = None;
            self._localization_in_flight = None;
            self._lifecycle_in_flight = None;
            self.in_flight = None;
            self.pending.clear();
        }
    }

    fn _next_progress(&mut self) -> Option<(Channel<SettingsEvent>, SettingsEvent)> {
        if self.in_flight.is_some() {
            return None;
        }
        let channel = self.updates.clone()?;
        let update = self.pending.pop_front()?;
        self.next_delivery_id += 1;
        self.in_flight = Some(self.next_delivery_id);
        Some((
            channel,
            SettingsEvent::Application {
                update,
                delivery_id: self.in_flight
            }
        ))
    }
}

#[cfg(test)]
#[path = "../../tests/settings/SettingsApplications.rs"]
mod tests;
