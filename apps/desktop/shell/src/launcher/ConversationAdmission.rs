use std::collections::{HashMap, VecDeque};

use nanika_protocol::{
    ConversationEvent, ConversationPermission, ConversationPromptPart, ConversationView
};

const MAX_AUTHORIZED_ATTACHMENTS: usize = 64;

/// One live route owns this bounded admission state. Publication changes never reset consumed
/// submissions within a binding, even when the provider reply is lost or reports a failure.
#[derive(Default)]
pub(crate) struct ConversationAdmission {
    _binding: String,
    _binding_revision: u64,
    _submission: u32,
    _permissions: HashMap<String, (ConversationPermission, u64, bool)>,
    _attachments: HashMap<String, (String, u64, bool)>,
    _attachment_order: VecDeque<String>
}

#[cfg(test)]
#[path = "../../tests/launcher/ConversationAdmission.rs"]
mod tests;

impl ConversationAdmission {
    pub(crate) fn snapshot(&self, route_id: u64) -> super::ConversationInputSnapshot {
        let mut consumed_permissions = self
            ._permissions
            .iter()
            .filter(|(_, (_, _, consumed))| *consumed)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        consumed_permissions.sort_unstable();
        super::ConversationInputSnapshot {
            route_id,
            binding: self._binding.clone(),
            next_submission: self
                ._submission
                .checked_add(1)
                .and_then(std::num::NonZeroU32::new),
            consumed_permissions
        }
    }

    pub(crate) fn observe(&mut self, view: &ConversationView, revision: u64) {
        if self._binding != view.binding {
            self._binding.clone_from(&view.binding);
            self._binding_revision = revision;
            self._submission = 0;
            self._permissions.clear();
            self._attachments.clear();
            self._attachment_order.clear();
        }
        self._permissions
            .retain(|id, _| view.permissions.iter().any(|request| &request.id == id));
        for permission in &view.permissions {
            let current = self
                ._permissions
                .entry(permission.id.clone())
                .or_insert_with(|| (permission.clone(), revision, false));
            if current.0 != *permission {
                // A changed prompt/option is a new consent surface. Never apply input reviewed
                // before the change, and never revive a decision already handed to the provider.
                *current = (permission.clone(), revision, current.2);
            }
        }
    }

    /// Record host-verified file selections or native drops for this binding only.
    pub(crate) fn authorize_attachments(
        &mut self,
        binding: &str,
        parts: &[ConversationPromptPart]
    ) -> Result<(), String> {
        if binding != self._binding {
            return Err("The conversation changed. Use its current controls.".into());
        }
        for part in parts {
            if let ConversationPromptPart::File {
                name,
                path,
                size,
                image,
                ..
            } = part
            {
                let metadata = (name.clone(), *size, *image);
                if self._attachments.insert(path.clone(), metadata).is_none() {
                    self._attachment_order.push_back(path.clone());
                    while self._attachment_order.len() > MAX_AUTHORIZED_ATTACHMENTS {
                        if let Some(evicted) = self._attachment_order.pop_front() {
                            self._attachments.remove(&evicted);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn admit(&mut self, event: &ConversationEvent, revision: u64) -> Result<(), String> {
        if event.binding() != self._binding || revision < self._binding_revision {
            return Err("The conversation changed. Use its current controls.".into());
        }
        match event {
            ConversationEvent::PromptSubmitted {
                submission_id,
                parts,
                ..
            } => {
                if submission_id.get() <= self._submission {
                    return Err(
                        "This conversation submission was already consumed or superseded.".into()
                    );
                }
                for part in parts {
                    if let ConversationPromptPart::File {
                        name,
                        path,
                        size,
                        image,
                        ..
                    } = part
                    {
                        let authorized = self._attachments.get(path).is_some_and(
                            |(expected_name, expected_size, expected_image)| {
                                expected_name == name
                                    && expected_size == size
                                    && expected_image == image
                            }
                        );
                        if !authorized {
                            return Err("Attachment was not authorized by the host.".into());
                        }
                    }
                }
                self._submission = submission_id.get();
            }
            ConversationEvent::TextSubmitted { submission_id, .. }
            | ConversationEvent::OptionSelected { submission_id, .. }
            | ConversationEvent::ActionInvoked { submission_id, .. } => {
                if submission_id.get() <= self._submission {
                    return Err(
                        "This conversation submission was already consumed or superseded.".into()
                    );
                }
                self._submission = submission_id.get();
            }
            ConversationEvent::PermissionSelected { request_id, .. } => {
                let (_, published, consumed) = self
                    ._permissions
                    .get_mut(request_id)
                    .ok_or("This permission request is no longer pending.")?;
                if revision < *published || *consumed {
                    return Err("This permission request changed or was already answered.".into());
                }
                *consumed = true;
            }
        }
        Ok(())
    }
}
