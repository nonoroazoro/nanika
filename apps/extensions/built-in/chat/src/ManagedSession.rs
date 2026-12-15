use nanika_extension_chat::session::SessionLocator;
use nanika_extension_chat::{Provider, ProviderSettings, SavedProviderSession};
use nanika_platform::ResolvedExecutable;

use crate::chat_conversation::ChatConversation;

/// Lifecycle state of the provider worker paired with one [`ManagedSession`].
pub(crate) enum SessionWorkerState {
    Idle,
    PendingStart {
        initial: Option<SessionLocator>,
        restore_saved: bool
    },
    Running,
    Restarting {
        initial: Option<SessionLocator>
    },
    Retiring
}

/// Unified state for either the currently visible or a parked background conversation.
pub(crate) struct ManagedSession {
    pub(crate) provider: Provider,
    pub(crate) conversation: ChatConversation,
    pub(crate) selected: Option<SavedProviderSession>,
    pub(crate) executable: Option<ResolvedExecutable>,
    pub(crate) connection_settings: Option<ProviderSettings>,
    pub(crate) worker_state: SessionWorkerState
}

impl ManagedSession {
    pub(crate) fn is_running(&self) -> bool {
        matches!(self.worker_state, SessionWorkerState::Running)
    }

    pub(crate) fn is_restarting(&self) -> bool {
        matches!(self.worker_state, SessionWorkerState::Restarting { .. })
    }

    pub(crate) fn is_waiting_exit(&self) -> bool {
        matches!(
            self.worker_state,
            SessionWorkerState::Running
                | SessionWorkerState::Restarting { .. }
                | SessionWorkerState::Retiring
        )
    }

    pub(crate) fn needs_executable_discovery(&self) -> bool {
        matches!(
            self.worker_state,
            SessionWorkerState::PendingStart {
                restore_saved: false,
                ..
            }
        ) && self.executable.is_none()
    }

    pub(crate) fn mark_configuration_changed(
        &mut self,
        configured: Option<ProviderSettings>
    ) -> bool {
        let changed = self.connection_settings != configured
            || (configured.is_none() && self.executable.is_some())
            || (configured.is_some()
                && self.executable.is_none()
                && (!self.is_running() || self.conversation.connection_changed));
        let executable_changed = configured.is_none()
            || self.connection_settings.as_ref().map(|s| &s.executable)
                != configured.as_ref().map(|s| &s.executable);
        if changed && executable_changed {
            self.executable = None;
        }
        self.conversation.connection_changed = changed;
        changed
    }

    pub(crate) fn apply_resolved_executable(
        &mut self,
        executable: ResolvedExecutable,
        settings: Option<ProviderSettings>
    ) {
        if let Some(selected) = &mut self.selected {
            selected.executable = executable.candidate.canonical_path.clone();
        }
        if let Some(settings) = settings {
            self.connection_settings = Some(settings);
        }
        self.executable = Some(executable);
        self.conversation.connection_changed = false;
    }

    pub(crate) fn current_resumable_locator(&self) -> Option<SessionLocator> {
        self.selected
            .as_ref()
            .filter(|saved| !saved.session.session_id.is_empty())
            .map(|saved| saved.session.clone())
    }

    pub(crate) fn resumable_locator(
        &self,
        provider: Provider,
        executable: &std::path::Path,
        data_root: &std::path::Path
    ) -> Option<SessionLocator> {
        self.selected
            .as_ref()
            .filter(|saved| {
                saved.matches(provider, executable, data_root)
                    && !saved.session.session_id.is_empty()
            })
            .map(|saved| saved.session.clone())
    }
}
