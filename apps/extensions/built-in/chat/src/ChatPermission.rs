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
        description_key: &'static str,
        labels: Vec<nanika_protocol::LocalizedText>
    ) -> Option<Self> {
        let description = Self::_describe_input(&request.input);
        if labels.len() != request.options.len()
            || description.trim().is_empty()
            || description.chars().count() > 2048
            || description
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
            .map(|(index, _)| ConversationPermissionOption {
                id: format!("option-{index}"),
                title: labels[index].clone()
            })
            .collect();
        Some(Self {
            publication: ConversationPermission {
                id,
                description: nanika_protocol::message(description_key, []),
                details: Some(description),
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

    fn _describe_input(input: &serde_json::Value) -> String {
        if let Some(fields) = input.as_object()
            && !fields.is_empty()
            && fields
                .iter()
                .all(|(key, value)| matches!(key.as_str(), "command" | "cwd") && value.is_string())
        {
            // Keep the native field names and complete values. Unknown inputs retain
            // their full JSON structure rather than silently omitting consent details.
            return fields
                .iter()
                .map(|(key, value)| format!("{key}:\n{}", value.as_str().unwrap()))
                .collect::<Vec<_>>()
                .join("\n\n");
        }
        serde_json::to_string_pretty(input).expect("JSON values serialize without failure")
    }
}

#[cfg(test)]
#[path = "../tests/ChatPermission.rs"]
mod tests;
