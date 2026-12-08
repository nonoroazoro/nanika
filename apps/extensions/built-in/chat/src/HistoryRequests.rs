use nanika_extension_chat::session::SessionCommand;

/// One read-only connection serves coalesced requests without blocking active turns.
#[derive(Default)]
pub(crate) struct HistoryRequests {
    pub active: Option<u64>,
    _pending: std::collections::VecDeque<(u64, SessionCommand)>
}

impl HistoryRequests {
    pub fn push(&mut self, owner: u64, command: SessionCommand) {
        self._pending.retain(|(candidate, _)| *candidate != owner);
        self._pending.push_back((owner, command));
    }

    /// Native session switches transfer the retained history route and its in-flight read.
    pub fn transfer(&mut self, previous: u64, current: u64) {
        if previous == current {
            return;
        }
        if self.active == Some(previous) {
            self.active = Some(current);
        }
        for (owner, _) in &mut self._pending {
            if *owner == previous {
                *owner = current;
            }
        }
    }

    pub fn failed(
        &mut self,
        error: std::io::Error
    ) -> Option<(u64, nanika_extension_chat::session::SessionEvent)> {
        let owner = self.active.take()?;
        let event = nanika_extension_chat::session::SessionEvent::History(Err(error));
        Some((owner, event))
    }

    pub fn peek_next_owner(&self) -> Option<u64> {
        self.active
            .is_none()
            .then(|| self._pending.front().map(|(owner, _)| *owner))
            .flatten()
    }

    pub fn discard_next(&mut self) {
        if self.active.is_none() {
            self._pending.pop_front();
        }
    }

    pub fn next(&mut self) -> Option<SessionCommand> {
        if self.active.is_some() {
            return None;
        }
        let (owner, command) = self._pending.pop_front()?;
        self.active = Some(owner);
        Some(command)
    }

    pub fn requeue(&mut self, command: SessionCommand) {
        if let Some(owner) = self.active.take() {
            self._pending.push_front((owner, command));
        }
    }
}

#[cfg(test)]
#[path = "../tests/HistoryRequests.rs"]
mod tests;
