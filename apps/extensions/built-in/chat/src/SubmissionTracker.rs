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
    _native_turn_active: bool,
    _renames: HashSet<u32>,
    _config_submissions: HashSet<(String, u32)>,
    _pending_stop: Option<(String, NonZeroU32)>,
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
            _native_turn_active: false,
            _renames: HashSet::new(),
            _config_submissions: HashSet::new(),
            _pending_stop: None,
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
        !self._prompts.is_empty() || self._native_turn_active
    }

    pub(crate) fn active_prompt_count(&self) -> usize {
        self._prompts.len() + usize::from(self._native_turn_active)
    }

    pub(crate) fn active_rename_count(&self) -> usize {
        self._renames.len()
    }

    pub(crate) fn has_background_work(&self) -> bool {
        !self._prompts.is_empty() || !self._renames.is_empty() || self._native_turn_active
    }

    pub(crate) fn admit(&mut self, submission_id: NonZeroU32) -> Result<(), String> {
        if submission_id.get() <= self._submission {
            return Err("stale submission".into());
        }
        self._submission = submission_id.get();
        self._pending_stop = None;
        self._operation = Some(ConversationOperation {
            submission_id,
            state: ConversationOperationState::Admitted {}
        });
        Ok(())
    }

    pub(crate) fn admit_config(&mut self, submission_id: NonZeroU32) -> Result<(), String> {
        if submission_id.get() <= self._submission {
            return Err("stale submission".into());
        }
        self._submission = submission_id.get();
        // Keep `_pending_stop` intact so an active prompt stop still settles once the turn ends.
        self._config_submissions
            .insert((self._binding.clone(), submission_id.get()));
        self._operation = Some(ConversationOperation {
            submission_id,
            state: ConversationOperationState::Admitted {}
        });
        Ok(())
    }

    pub(crate) fn start_stop(&mut self, submission_id: NonZeroU32) -> Result<(), String> {
        self.admit(submission_id)?;
        if self.has_active_prompts() {
            self._pending_stop = Some((self._binding.clone(), submission_id));
        }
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

    pub(crate) fn start_native_turn(&mut self) {
        self._native_turn_active = true;
    }

    pub(crate) fn complete_native_turn(&mut self, result: Result<(), &str>) {
        self._native_turn_active = false;
        let _ = self._settle_stop(result);
    }

    pub(crate) fn complete_rename(&mut self, request: u32, result: Result<(), &str>) {
        self._renames.remove(&request);
        self._settle_request(request, result);
    }

    pub(crate) fn complete_config(&mut self) {
        if let Some(operation) = &mut self._operation
            && matches!(operation.state, ConversationOperationState::Admitted {})
            && self
                ._config_submissions
                .remove(&(self._binding.clone(), operation.submission_id.get()))
        {
            operation.state = ConversationOperationState::Completed {};
        }
        self.complete_if_idle();
    }

    pub(crate) fn complete_if_idle(&mut self) {
        if !self.has_background_work()
            && let Some(operation) = &mut self._operation
            && matches!(operation.state, ConversationOperationState::Admitted {})
        {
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
        self._pending_stop = None;
        if let Some(operation) = &mut self._operation {
            operation.state = ConversationOperationState::Failed {
                message: Self::_sanitize_error(message.into())
            };
        }
    }

    pub(crate) fn clear_for_failure(&mut self) {
        self._prompts.clear();
        self._native_turn_active = false;
        self._renames.clear();
        self._requests.clear();
        self._config_submissions.clear();
        self._pending_stop = None;
    }

    pub(crate) fn rebind(&mut self) {
        self._binding_epoch += 1;
        self._binding = format!(
            "{}-conversation-{}-{}",
            self._provider_id, self._owner, self._binding_epoch
        );
        self._submission = 0;
        self._config_submissions.clear();
        self._pending_stop = None;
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
        if self._settle_stop(result) {
            return;
        }
        let is_idle = !self.has_background_work();
        let active_request_matches = self._operation.as_ref().is_some_and(|op| {
            self._requests
                .values()
                .any(|(binding, id)| binding == &self._binding && *id == op.submission_id.get())
        });
        if let Some(operation) = &mut self._operation {
            if Some(operation.submission_id.get()) == submission {
                Self::_apply_result_to_operation(operation, result);
            } else if is_idle
                && !active_request_matches
                && matches!(operation.state, ConversationOperationState::Admitted {})
            {
                operation.state = ConversationOperationState::Completed {};
            }
        }
    }

    fn _settle_stop(&mut self, result: Result<(), &str>) -> bool {
        if !self.has_active_prompts()
            && self
                ._pending_stop
                .as_ref()
                .is_some_and(|(binding, _)| binding == &self._binding)
        {
            let (_, submission_id) = self._pending_stop.take().unwrap();
            if let Some(operation) = &mut self._operation
                && operation.submission_id == submission_id
                && matches!(operation.state, ConversationOperationState::Admitted {})
            {
                Self::_apply_result_to_operation(operation, result);
                return true;
            }
        }
        false
    }

    fn _apply_result_to_operation(operation: &mut ConversationOperation, result: Result<(), &str>) {
        operation.state = match result {
            Ok(()) => ConversationOperationState::Completed {},
            Err(error) => ConversationOperationState::Failed {
                message: Self::_sanitize_error(LocalizedText::Literal(error.to_owned()))
            }
        };
    }

    fn _sanitize_error(message: LocalizedText) -> LocalizedText {
        match message {
            LocalizedText::Literal(text) => {
                let sanitized = nanika_extension_chat::sanitize_metadata(&text, 512);
                if sanitized.is_empty() {
                    nanika_protocol::message("conversation-error", [])
                } else {
                    LocalizedText::Literal(sanitized)
                }
            }
            reference => reference
        }
    }
}
