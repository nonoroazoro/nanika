use std::ops::Deref;

use nanika_protocol::View;

use super::{ConversationAdmission, ConversationInputSnapshot, ExtensionViewSnapshot, RouteState};

/// Pairs one live extension view snapshot with its route-scoped interaction state.
pub(crate) struct NavigationRoute {
    pub(crate) snapshot: ExtensionViewSnapshot,
    pub(crate) state: RouteState
}

impl NavigationRoute {
    pub(crate) fn new(snapshot: ExtensionViewSnapshot) -> Self {
        let state = match snapshot.view.as_ref() {
            View::Conversation { conversation } => {
                let mut admission = ConversationAdmission::default();
                admission.observe(conversation, snapshot.revision);
                RouteState::Conversation(admission)
            }
            _ => RouteState::Standard
        };
        Self { snapshot, state }
    }

    pub(crate) fn replace_view(&mut self, revision: u64, view: View) {
        self.snapshot.view = std::sync::Arc::new(view);
        self.snapshot.revision = revision;
        self._sync_state();
    }

    pub(crate) fn conversation_input(&self) -> Option<ConversationInputSnapshot> {
        match &self.state {
            RouteState::Standard => None,
            RouteState::Conversation(admission) => Some(admission.snapshot(self.snapshot.route_id))
        }
    }

    pub(crate) fn conversation_mut(&mut self) -> Option<&mut ConversationAdmission> {
        match &mut self.state {
            RouteState::Standard => None,
            RouteState::Conversation(admission) => Some(admission)
        }
    }

    fn _sync_state(&mut self) {
        match self.snapshot.view.as_ref() {
            View::Conversation { conversation } => match &mut self.state {
                RouteState::Conversation(admission) => {
                    admission.observe(conversation, self.snapshot.revision);
                }
                RouteState::Standard => {
                    let mut admission = ConversationAdmission::default();
                    admission.observe(conversation, self.snapshot.revision);
                    self.state = RouteState::Conversation(admission);
                }
            },
            _ => {
                self.state = RouteState::Standard;
            }
        }
    }
}

impl Deref for NavigationRoute {
    type Target = ExtensionViewSnapshot;

    fn deref(&self) -> &Self::Target {
        &self.snapshot
    }
}
