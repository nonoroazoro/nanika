use std::collections::BTreeMap;

use nanika_extension_chat::{ChatConfig, Provider};
use nanika_protocol::Message;

use crate::chat_effect::ChatEffect;
use crate::managed_session::{ManagedSession, SessionWorkerState};

/// Owns active and parked [`ManagedSession`] entries, worker IDs, and aggregate background work notices.
#[derive(Default)]
pub(crate) struct SessionPool {
    _sessions: BTreeMap<u64, ManagedSession>,
    _active: Option<u64>,
    _next_owner: u64,
    _reported_work: bool
}

impl SessionPool {
    pub(crate) fn allocate_owner(&mut self) -> u64 {
        let owner = self
            ._next_owner
            .checked_add(1)
            .expect("worker identity exhausted");
        self._next_owner = owner;
        owner
    }

    pub(crate) fn active_owner(&self) -> Option<u64> {
        self._active
    }

    pub(crate) fn active(&self) -> Option<&ManagedSession> {
        self._active.and_then(|owner| self._sessions.get(&owner))
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut ManagedSession> {
        self._active
            .and_then(|owner| self._sessions.get_mut(&owner))
    }

    pub(crate) fn get(&self, owner: u64) -> Option<&ManagedSession> {
        self._sessions.get(&owner)
    }

    pub(crate) fn get_mut(&mut self, owner: u64) -> Option<&mut ManagedSession> {
        self._sessions.get_mut(&owner)
    }

    pub(crate) fn values_mut(
        &mut self
    ) -> std::collections::btree_map::IterMut<'_, u64, ManagedSession> {
        self._sessions.iter_mut()
    }

    pub(crate) fn insert_active(&mut self, owner: u64, session: ManagedSession) {
        self._active = Some(owner);
        self._sessions.insert(owner, session);
    }

    pub(crate) fn replace_active(
        &mut self,
        previous_owner: u64,
        new_owner: u64,
        mut next: ManagedSession,
        effects: &mut Vec<ChatEffect>
    ) {
        if let Some(current) = self._sessions.get_mut(&previous_owner) {
            current
                .conversation
                .transfer_history(&mut next.conversation);
        }
        self.park_active(effects);
        self.insert_active(new_owner, next);
        effects.push(ChatEffect::TransferHistoryOwner {
            previous: previous_owner,
            current: new_owner
        });
    }

    pub(crate) fn activate_parked(
        &mut self,
        previous_owner: u64,
        target_owner: u64,
        active_revision: u64,
        effects: &mut Vec<ChatEffect>
    ) {
        let target_revision = self
            ._sessions
            .get(&target_owner)
            .map(|target| target.conversation.revision())
            .unwrap_or(0);
        let next_revision = active_revision.max(target_revision) + 1;
        let mut target = self._sessions.remove(&target_owner).unwrap();
        // The host route survives session switches, so its revision must never
        // move backwards when an older parked conversation becomes visible.
        target.conversation.set_revision(next_revision);
        self.replace_active(previous_owner, target_owner, target, effects);
    }

    #[cfg(test)]
    pub(crate) fn remove(&mut self, owner: u64) -> Option<ManagedSession> {
        self._sessions.remove(&owner)
    }

    pub(crate) fn owners(&self) -> Vec<u64> {
        self._sessions.keys().copied().collect()
    }

    pub(crate) fn is_running(&self, owner: u64) -> bool {
        self._sessions
            .get(&owner)
            .is_some_and(ManagedSession::is_running)
    }

    pub(crate) fn has_background_work(&self) -> bool {
        self._sessions
            .values()
            .any(|session| session.conversation.has_background_work())
    }

    pub(crate) fn has_ready_pending_start(&self) -> bool {
        self._sessions.values().any(|session| {
            matches!(
                session.worker_state,
                SessionWorkerState::PendingStart {
                    restore_saved: false,
                    ..
                }
            )
        })
    }

    pub(crate) fn find_parked_by_native_session(
        &self,
        active_owner: u64,
        provider: Provider,
        session_id: &str
    ) -> Option<u64> {
        self._sessions.iter().find_map(|(&id, session)| {
            (id != active_owner
                && session.provider == provider
                && session.conversation.native_session() == Some(session_id))
            .then_some(id)
        })
    }

    pub(crate) fn park_active(&mut self, effects: &mut Vec<ChatEffect>) {
        let Some(owner) = self._active.take() else {
            return;
        };
        let Some(session) = self._sessions.get_mut(&owner) else {
            return;
        };
        session.conversation.open = false;
        let has_work = session.conversation.has_background_work();
        let has_native = session.conversation.native_session().is_some();
        let should_keep = match &mut session.worker_state {
            SessionWorkerState::Running => {
                if !has_work {
                    effects.push(ChatEffect::CloseSession { owner });
                    session.worker_state = SessionWorkerState::Retiring;
                }
                true
            }
            SessionWorkerState::Restarting { .. } => {
                if !has_work {
                    session.worker_state = SessionWorkerState::Retiring;
                }
                true
            }
            SessionWorkerState::Retiring => true,
            SessionWorkerState::PendingStart { .. } => has_work,
            SessionWorkerState::Idle => {
                if has_work {
                    session.conversation.disconnected(
                        "The agent could not be started. Reopen this conversation and try again."
                    );
                }
                has_native
            }
        };
        if !should_keep {
            self._sessions.remove(&owner);
            return;
        }
        while self._sessions.len() > 32 {
            let Some(evict) = self._sessions.iter().find_map(|(&id, entry)| {
                (id != owner
                    && matches!(entry.worker_state, SessionWorkerState::Idle)
                    && !entry.conversation.has_background_work())
                .then_some(id)
            }) else {
                break;
            };
            self._sessions.remove(&evict);
        }
    }

    pub(crate) fn prune_if_unreachable(&mut self, owner: u64) {
        if self._active != Some(owner)
            && self._sessions.get(&owner).is_some_and(|session| {
                matches!(session.worker_state, SessionWorkerState::Idle)
                    && !session.conversation.has_background_work()
                    && session.conversation.native_session().is_none()
            })
        {
            self._sessions.remove(&owner);
        }
    }

    pub(crate) fn push_work_notice(&mut self, effects: &mut Vec<ChatEffect>) {
        let active = self.has_background_work();
        if active != self._reported_work {
            self._reported_work = active;
            effects.push(ChatEffect::SendMessage(Message::BackgroundWorkChanged {
                active
            }));
        }
    }

    pub(crate) fn disconnect_active(&mut self, message: &str) -> bool {
        if let Some(session) = self.active_mut() {
            session.worker_state = if session.is_waiting_exit() {
                SessionWorkerState::Retiring
            } else {
                SessionWorkerState::Idle
            };
            session.conversation.disconnected(message);
            session.conversation.open
        } else {
            false
        }
    }

    pub(crate) fn mark_configuration_changed(
        &mut self,
        configuration: &ChatConfig
    ) -> (bool, bool) {
        let active_owner = self._active;
        let mut needs_background_scan = false;
        let mut notice = false;
        for (&owner, session) in &mut self._sessions {
            let configured = configuration.resolved_provider_settings(session.provider);
            let enabled = configured.is_some();
            let _ = session.mark_configuration_changed(configured);
            if Some(owner) == active_owner {
                session.conversation.advance_revision();
                notice |= session.conversation.open;
                needs_background_scan |= enabled && session.executable.is_none();
            } else {
                needs_background_scan |= enabled && session.needs_executable_discovery();
            }
        }
        (needs_background_scan, notice)
    }

    pub(crate) fn fail_pending_restores(&mut self, error: &str) -> bool {
        for session in self._sessions.values_mut() {
            if matches!(
                session.worker_state,
                SessionWorkerState::PendingStart {
                    restore_saved: true,
                    ..
                }
            ) {
                session.worker_state = SessionWorkerState::Idle;
                session.conversation.disconnected(error);
            }
        }
        if let Some(session) = self.active_mut() {
            session.conversation.state_failed(error);
            session.conversation.open
        } else {
            false
        }
    }
}
