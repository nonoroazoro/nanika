use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU32;

use nanika_extension_chat::Provider;
use nanika_protocol::{ConversationOperation, ConversationOperationState, LocalizedText};

/// Tracks route bindings, monotonic UI submission admission, native prompt/rename correlation,
/// and the latest visible [`ConversationOperation`].
pub(crate) struct SubmissionTracker {
    _provider_id: &'static str,
    _owner: u64,
    _binding: String,
    _binding_epoch: u64,
    _submission: u32,
    _next_request: u32,
    _requests: BTreeMap<u32, (String, u32)>,
    _prompts: HashSet<u32>,
    _renames: HashSet<u32>,
    _operation: Option<ConversationOperation>
}

impl SubmissionTracker {
    pub(crate) fn new(provider: Provider, owner: u64) -> Self {
        Self {
            _provider_id: provider.id(),
            _owner: owner,
            _binding: if owner == 0 {
                format!("{}-conversation", provider.id())
            } else {
                format!("{}-conversation-{owner}-1", provider.id())
            },
            _binding_epoch: 1,
            _submission: 0,
            _next_request: 0,
            _requests: BTreeMap::new(),
            _prompts: HashSet::new(),
            _renames: HashSet::new(),
            _operation: None
        }
    }

    pub(crate) fn binding(&self) -> &str {
        &self._binding
    }

    pub(crate) fn operation(&self) -> Option<&ConversationOperation> {
        self._operation.as_ref()
    }

    pub(crate) fn last_submission(&self) -> Option<NonZeroU32> {
        self._operation
            .as_ref()
            .map(|operation| operation.submission_id)
    }

    pub(crate) fn has_active_prompts(&self) -> bool {
        !self._prompts.is_empty()
    }

    pub(crate) fn has_background_work(&self) -> bool {
        !self._prompts.is_empty() || !self._renames.is_empty()
    }

    pub(crate) fn admit(&mut self, submission_id: NonZeroU32) -> Result<(), String> {
        if submission_id.get() <= self._submission {
            return Err("stale submission".into());
        }
        self._submission = submission_id.get();
        self._operation = Some(ConversationOperation {
            submission_id,
            state: ConversationOperationState::Admitted {}
        });
        Ok(())
    }

    pub(crate) fn start_prompt(&mut self, submission_id: NonZeroU32) -> Result<u32, String> {
        let request = self._allocate_request(submission_id.get())?;
        self._prompts.insert(request);
        Ok(request)
    }

    pub(crate) fn start_rename(&mut self, submission_id: NonZeroU32) -> Result<u32, String> {
        let request = self._allocate_request(submission_id.get())?;
        self._renames.insert(request);
        Ok(request)
    }

    pub(crate) fn complete_prompt(&mut self, request: u32, result: Result<(), &str>) {
        self._prompts.remove(&request);
        self._settle_request(request, result);
    }

    pub(crate) fn complete_rename(&mut self, request: u32, result: Result<(), &str>) {
        self._renames.remove(&request);
        self._settle_request(request, result);
    }

    pub(crate) fn complete_if_idle(&mut self) {
        if !self.has_background_work()
            && let Some(operation) = &mut self._operation
        {
            operation.state = ConversationOperationState::Completed {};
        }
    }

    pub(crate) fn complete_all(&mut self) {
        if let Some(operation) = &mut self._operation {
            operation.state = ConversationOperationState::Completed {};
        }
    }

    pub(crate) fn acknowledge_replacement(
        &mut self,
        submission_id: NonZeroU32,
        previous_binding: String
    ) {
        self._operation = Some(ConversationOperation {
            submission_id,
            state: ConversationOperationState::Replaced { previous_binding }
        });
    }

    pub(crate) fn fail_operation(&mut self, message: impl Into<LocalizedText>) {
        if let Some(operation) = &mut self._operation {
            let message = match message.into() {
                LocalizedText::Literal(text) => {
                    LocalizedText::Literal(text.chars().take(512).collect())
                }
                reference => reference
            };
            operation.state = ConversationOperationState::Failed { message };
        }
    }

    pub(crate) fn clear_for_failure(&mut self) {
        self._prompts.clear();
        self._renames.clear();
        self._requests.clear();
    }

    pub(crate) fn rebind(&mut self) {
        self._binding_epoch += 1;
        self._binding = format!(
            "{}-conversation-{}-{}",
            self._provider_id, self._owner, self._binding_epoch
        );
        self._submission = 0;
        self._operation = None;
    }

    // UI submission sequences restart with a route; native requests outlive that route.
    // Correlate acknowledgements without letting an old completion settle a new input.
    fn _allocate_request(&mut self, submission: u32) -> Result<u32, String> {
        let next = self
            ._next_request
            .checked_add(1)
            .ok_or("Conversation request limit reached")?
            .max(submission);
        self._next_request = next;
        self._requests
            .insert(next, (self._binding.clone(), submission));
        Ok(next)
    }

    fn _settle_request(&mut self, request: u32, result: Result<(), &str>) {
        let submission = self
            ._requests
            .remove(&request)
            .and_then(|(binding, submission)| (binding == self._binding).then_some(submission));
        if let Some(operation) = &mut self._operation
            && Some(operation.submission_id.get()) == submission
        {
            operation.state = match result {
                Ok(()) => ConversationOperationState::Completed {},
                Err(error) => ConversationOperationState::Failed {
                    message: error.chars().take(512).collect::<String>().into()
                }
            };
        }
    }
}
