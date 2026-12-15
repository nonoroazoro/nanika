use std::{collections::VecDeque, io};

use crate::{ProviderTurnOutcome, session::SessionEvent};

/// Bounded-order queue of prompts deferred while a native turn or transition completes.
#[derive(Default)]
pub(crate) struct PendingPromptQueue(VecDeque<(u32, crate::ProviderPrompt)>);

impl PendingPromptQueue {
    pub(crate) fn new() -> Self {
        Self(VecDeque::new())
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn insert_ordered(&mut self, submission: u32, prompt: crate::ProviderPrompt) {
        let pos = self
            .0
            .partition_point(|(existing, _)| *existing <= submission);
        self.0.insert(pos, (submission, prompt));
    }

    pub(crate) fn pop_front(&mut self) -> Option<(u32, crate::ProviderPrompt)> {
        self.0.pop_front()
    }

    pub(crate) fn drain_cancelled(
        &mut self,
        events: &impl Fn(SessionEvent) -> io::Result<()>
    ) -> io::Result<()> {
        while let Some((submission, _)) = self.0.pop_front() {
            events(SessionEvent::Finished {
                submission,
                result: Ok(ProviderTurnOutcome::Cancelled)
            })
            .map_err(io::Error::other)?;
        }
        Ok(())
    }
}
