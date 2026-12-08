use nanika_extension_chat::session::SessionLocator;
use nanika_extension_chat::{Provider, ProviderSettings, SavedProviderSession};
use nanika_platform::ResolvedExecutable;

use crate::chat_conversation::ChatConversation;

/// Lifecycle state of the provider worker paired with one [`ManagedSession`].
pub(crate) enum SessionWorkerState {
    Idle,
    PendingStart {
        executable: Option<ResolvedExecutable>,
        initial: Option<SessionLocator>,
        restore_saved: bool
    },
    Running,
    Restarting {
        executable: ResolvedExecutable,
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

    pub(crate) fn is_retiring(&self) -> bool {
        matches!(self.worker_state, SessionWorkerState::Retiring)
    }

    pub(crate) fn needs_executable_discovery(&self) -> bool {
        match &self.worker_state {
            SessionWorkerState::PendingStart {
                executable,
                restore_saved,
                ..
            } => !restore_saved && executable.is_none(),
            _ => false
        }
    }
}
