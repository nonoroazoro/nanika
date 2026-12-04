use serde::{Deserialize, Serialize};

use crate::{ActionInvocation, ConversationView};

/// Session-bound input. The enclosing route supplies extension instance and view authority.
/// Submission IDs increase within a binding. The host must reject consumed or out-of-order IDs
/// rather than retaining an unbounded set of arbitrary identifiers for replay protection.
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ConversationEvent {
    TextSubmitted {
        binding: String,
        control_id: String,
        submission_id: std::num::NonZeroU32,
        text: String
    },
    PromptSubmitted {
        binding: String,
        control_id: String,
        submission_id: std::num::NonZeroU32,
        parts: Vec<crate::ConversationPromptPart>
    },
    OptionSelected {
        binding: String,
        control_id: String,
        submission_id: std::num::NonZeroU32,
        value: String
    },
    ActionInvoked {
        binding: String,
        submission_id: std::num::NonZeroU32,
        action_id: String,
        invocation: ActionInvocation
    },
    PermissionSelected {
        binding: String,
        request_id: String,
        option_id: String
    }
}

impl ConversationEvent {
    /// A transport reply must establish admission before the host clears a submitted draft.
    pub fn validate_response(&self, view: Option<&crate::View>) -> Result<(), String> {
        let conversation = match view {
            Some(crate::View::Conversation { conversation }) => Some(conversation.as_ref()),
            _ => None
        };
        match self {
            Self::TextSubmitted { submission_id, .. }
            | Self::PromptSubmitted { submission_id, .. } => {
                let conversation =
                    conversation.ok_or("text submission requires a conversation response")?;
                let operation = conversation
                    .operation
                    .as_ref()
                    .filter(|operation| operation.submission_id == *submission_id)
                    .ok_or("text submission response did not acknowledge its submission")?;
                if conversation.binding == self.binding() {
                    if matches!(
                        operation.state,
                        crate::ConversationOperationState::Pending {}
                            | crate::ConversationOperationState::Replaced { .. }
                    ) {
                        return Err("text submission response did not settle admission".into());
                    }
                } else if !matches!(
                    &operation.state,
                    crate::ConversationOperationState::Replaced { previous_binding }
                        if previous_binding == self.binding()
                ) {
                    return Err("text submission requires its bound conversation response".into());
                }
            }
            Self::OptionSelected { submission_id, .. } => {
                let conversation = conversation
                    .filter(|view| view.binding == self.binding())
                    .ok_or("option selection requires its bound conversation response")?;
                let operation = conversation
                    .operation
                    .as_ref()
                    .filter(|operation| operation.submission_id == *submission_id)
                    .ok_or("option selection response did not acknowledge its submission")?;
                if matches!(
                    operation.state,
                    crate::ConversationOperationState::Pending {}
                        | crate::ConversationOperationState::Replaced { .. }
                ) {
                    return Err("option selection response did not settle admission".into());
                }
            }

            Self::PermissionSelected { request_id, .. } => {
                let conversation = conversation
                    .filter(|view| view.binding == self.binding())
                    .ok_or("permission response requires its bound conversation")?;
                if conversation
                    .permissions
                    .iter()
                    .any(|permission| &permission.id == request_id)
                {
                    return Err("permission response did not consume its pending request".into());
                }
            }
            // Actions may navigate to native history or another conversation. Their enclosing
            // ViewUpdated response acknowledges dispatch; text admission has stricter semantics.
            Self::ActionInvoked { .. } => {}
        }
        Ok(())
    }

    /// Check current publication, never the snapshot captured before streamed text arrived.
    /// Deduplication and retirement still belong to the enclosing host route admission owner.
    pub fn validate_for(&self, view: &ConversationView) -> Result<(), String> {
        view.validate()?;
        if self.binding() != view.binding {
            return Err("conversation binding changed".into());
        }
        match self {
            Self::TextSubmitted {
                control_id, text, ..
            } => _authorize_text(view, control_id, text)?,
            Self::PromptSubmitted {
                control_id, parts, ..
            } => {
                if control_id != &view.composer.id || parts.is_empty() || parts.len() > 128 {
                    return Err("invalid structured prompt".into());
                }
                let mut files = std::collections::HashSet::new();
                for part in parts {
                    part.validate()?;
                    if let crate::ConversationPromptPart::File { id, .. } = part {
                        if !files.insert(id) || files.len() > 16 {
                            return Err("invalid attachment count or duplicate identity".into());
                        }
                    }
                }
                let text = parts
                    .iter()
                    .map(crate::ConversationPromptPart::display_text)
                    .collect::<String>();
                _authorize_text(view, control_id, &text)?;
            }
            Self::OptionSelected {
                control_id, value, ..
            } => {
                if !view.selects.iter().any(|select| {
                    select.id == *control_id
                        && select.enabled
                        && select.options.iter().any(|option| option.value == *value)
                }) {
                    return Err("conversation option is unavailable".into());
                }
            }
            Self::ActionInvoked {
                action_id,
                invocation,
                ..
            } => _authorize_action(view, action_id, *invocation)?,
            Self::PermissionSelected {
                request_id,
                option_id,
                ..
            } => {
                if !view.permissions.iter().any(|permission| {
                    &permission.id == request_id
                        && permission
                            .options
                            .iter()
                            .any(|option| &option.id == option_id)
                }) {
                    return Err("conversation permission choice is no longer pending".into());
                }
            }
        }
        Ok(())
    }

    pub fn binding(&self) -> &str {
        match self {
            Self::TextSubmitted { binding, .. }
            | Self::PromptSubmitted { binding, .. }
            | Self::OptionSelected { binding, .. }
            | Self::ActionInvoked { binding, .. }
            | Self::PermissionSelected { binding, .. } => binding
        }
    }
}

fn _authorize_text(view: &ConversationView, control_id: &str, text: &str) -> Result<(), String> {
    let (input, rename) = if control_id == view.composer.id {
        (&view.composer, false)
    } else {
        (
            view.rename
                .as_ref()
                .filter(|input| input.id == control_id)
                .ok_or("conversation text control is not published")?,
            true
        )
    };
    if !view.actions.iter().any(|action| {
        action.id == input.action_id && action.allows_invocation(ActionInvocation::Explicit)
    }) {
        return Err("conversation text control is disabled".into());
    }
    crate::view::validate_text("conversation input", text, input.max_chars as usize, false)?;
    if rename && text.chars().any(char::is_control) {
        return Err("conversation title must be a single line".into());
    }
    Ok(())
}

fn _authorize_action(
    view: &ConversationView,
    action_id: &str,
    invocation: ActionInvocation
) -> Result<(), String> {
    // Input actions require their text event, never an empty ordinary invocation.
    if action_id == view.composer.action_id
        || view
            .rename
            .as_ref()
            .is_some_and(|input| action_id == input.action_id)
        || !view
            .actions
            .iter()
            .any(|action| action.id == action_id && action.allows_invocation(invocation))
    {
        return Err("conversation action is not available".into());
    }
    Ok(())
}
