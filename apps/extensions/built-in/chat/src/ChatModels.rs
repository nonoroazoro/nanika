use nanika_extension_chat::ProviderSelect;
use nanika_protocol::{ConversationSelect, ViewFilterOption, message};

/// The native configuration snapshot owns model identities and availability.
#[derive(Clone, Default)]
pub(crate) struct ChatModels {
    _config: Option<String>,
    _current: String,
    _choices: Vec<(String, String)>
}

impl ChatModels {
    pub(crate) fn replace(&mut self, options: Option<&ProviderSelect>) {
        self._config = None;
        self._choices.clear();
        let Some(select) = options else {
            return;
        };
        let entries: Vec<_> = select.options.iter().collect();
        let config = select.id.clone();
        if !_valid(&config, 128)
            || entries.is_empty()
            || entries.len() > 128
            || !entries
                .iter()
                .any(|entry| entry.value == select.current_value)
            || entries
                .iter()
                .any(|entry| !_valid(&entry.value.to_string(), 128) || !_valid(&entry.name, 128))
            || entries
                .iter()
                .map(|entry| &entry.value)
                .collect::<std::collections::HashSet<_>>()
                .len()
                != entries.len()
        {
            return;
        }
        self._config = Some(config);
        self._current = select.current_value.to_string();
        self._choices = entries
            .into_iter()
            .map(|entry| (entry.value.to_string(), entry.name.clone()))
            .collect();
    }

    pub(crate) fn control(
        &self,
        enabled: bool,
        provider: nanika_extension_chat::Provider
    ) -> Option<ConversationSelect> {
        self._config.as_ref()?;
        Some(ConversationSelect {
            id: "model".into(),
            title: message("model-title", []),
            selected_value: self._current.clone(),
            options: self
                ._choices
                .iter()
                .map(|(value, title)| ViewFilterOption {
                    value: value.clone(),
                    title: title.clone().into(),
                    group: provider
                        .adapter()
                        .ok()
                        .and_then(|adapter| {
                            adapter
                                .model_group(value)
                                .or_else(|| adapter.model_group(title))
                        })
                        .map(Into::into)
                })
                .collect(),
            summary_index: None,
            enabled
        })
    }

    pub(crate) fn choose(&self, value: &str) -> Result<(String, String), String> {
        if !self._choices.iter().any(|(id, _)| id == value) {
            return Err("Model choice is unavailable".into());
        }
        Ok((
            self._config
                .clone()
                .ok_or("Model configuration unavailable")?,
            value.into()
        ))
    }
}

fn _valid(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "../tests/ChatModels.rs"]
mod tests;
