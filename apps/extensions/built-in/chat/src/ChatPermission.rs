use nanika_extension_chat::{ProviderPermission, ProviderPermissionDecision};
use nanika_protocol::{ConversationPermission, ConversationPermissionOption};
use std::io::Error;

pub(crate) struct ChatPermission {
    pub publication: ConversationPermission,
    _options: Vec<String>,
    _responder: nanika_extension_chat::PermissionResponder,
    _native_id: String
}

impl ChatPermission {
    pub(crate) fn new(
        id: String,
        native_id: String,
        request: ProviderPermission,
        responder: nanika_extension_chat::PermissionResponder,
        description: nanika_protocol::LocalizedText,
        labels: Vec<nanika_protocol::LocalizedText>
    ) -> Option<Self> {
        let description_text = nanika_extension_chat::describe_permission_input(&request.input);
        let description_len = description_text.chars().count();
        if labels.len() != request.options.len()
            || description_text.trim().is_empty()
            || description_len > 2048
            || description_text
                .chars()
                .any(|value| value.is_control() && !matches!(value, '\n' | '\r' | '\t'))
            || request.options.is_empty()
            || request.options.len() > 16
            || request.options.iter().any(|option| {
                option.name.trim().is_empty()
                    // Fluent isolates interpolated native rule text with two directional markers.
                    || option.name.chars().count() > 126
                    || option.name.chars().any(char::is_control)
            })
        {
            let _ = responder.respond_with_error(Error::new(
                std::io::ErrorKind::InvalidInput,
                "Invalid permission request"
            ));
            return None;
        }
        let options = request
            .options
            .iter()
            .enumerate()
            .map(|(index, option)| ConversationPermissionOption {
                id: format!("option-{index}"),
                title: labels[index].clone(),
                tone: option.tone
            })
            .collect();
        Some(Self {
            publication: ConversationPermission {
                id,
                description,
                details: Some(description_text),
                options
            },
            _options: request
                .options
                .into_iter()
                .map(|option| option.id)
                .collect(),
            _responder: responder,
            _native_id: native_id
        })
    }

    pub(crate) fn belongs_to(&self, native_id: &str) -> bool {
        self._native_id == native_id
    }

    pub(crate) fn select(self, id: &str) -> Result<(), Error> {
        let index = self
            .publication
            .options
            .iter()
            .position(|option| option.id == id)
            .ok_or_else(|| {
                Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Invalid permission choice"
                )
            })?;
        self._responder
            .respond(ProviderPermissionDecision::Selected(
                self._options[index].clone()
            ))
    }

    pub(crate) fn cancel(self) {
        let _ = self
            ._responder
            .respond(ProviderPermissionDecision::Cancelled);
    }
}

#[cfg(test)]
#[path = "../tests/ChatPermission.rs"]
mod tests;
