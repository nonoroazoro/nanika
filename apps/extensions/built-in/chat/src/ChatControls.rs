use std::collections::HashSet;

use nanika_extension_chat::{ProviderChoice, ProviderSelect};
use nanika_protocol::{
    ConversationSelect, ConversationSelectPresentation, LocalizedText, ViewFilterOption
};

const MAX_PROVIDER_CONTROLS: usize = 7;

#[derive(Clone)]
struct ValidatedControl {
    id: String,
    title: Option<LocalizedText>,
    presentation: Option<ConversationSelectPresentation>,
    group: Option<String>,
    current_value: String,
    options: Vec<ProviderChoice>
}

/// Native configuration snapshots own control identities, values, and availability.
#[derive(Clone, Default)]
pub(crate) struct ChatControls {
    _controls: Vec<ValidatedControl>
}

impl ChatControls {
    pub(crate) fn replace(&mut self, controls: &[ProviderSelect]) {
        self._controls.clear();
        let mut seen_ids = HashSet::new();
        for select in controls {
            if self._controls.len() >= MAX_PROVIDER_CONTROLS {
                break;
            }
            if matches!(select.id.as_str(), "mode" | "composer" | "rename")
                || !seen_ids.insert(select.id.as_str())
            {
                continue;
            }
            if let Some(validated) = _validate(select) {
                self._controls.push(validated);
            }
        }
    }

    pub(crate) fn controls(
        &self,
        enabled: bool,
        provider: nanika_extension_chat::Provider,
        has_directory: bool
    ) -> Vec<ConversationSelect> {
        let adapter = provider.adapter();
        self._controls
            .iter()
            .map(|control| {
                let is_model = control.id == "model";
                let title = control
                    .title
                    .clone()
                    .unwrap_or_else(|| _default_title(&control.id));
                let options = control
                    .options
                    .iter()
                    .map(|choice| ViewFilterOption {
                        value: choice.value.clone(),
                        title: choice.name.clone().into(),
                        group: choice
                            .group
                            .clone()
                            .or_else(|| {
                                is_model.then(|| {
                                    adapter
                                        .model_group(&choice.value)
                                        .or_else(|| adapter.model_group(&choice.name))
                                })?
                            })
                            .map(Into::into)
                    })
                    .collect();
                ConversationSelect {
                    id: control.id.clone(),
                    title,
                    selected_value: control.current_value.clone(),
                    options,
                    summary_index: is_model.then(|| u8::from(has_directory)),
                    presentation: control.presentation,
                    group: control.group.clone(),
                    enabled
                }
            })
            .collect()
    }

    pub(crate) fn choose(&self, control_id: &str, value: &str) -> Result<(String, String), String> {
        let control = self
            ._controls
            .iter()
            .find(|control| control.id == control_id)
            .ok_or("Configuration unavailable")?;
        if !control.options.iter().any(|choice| choice.value == value) {
            return Err("Configuration choice is unavailable".into());
        }
        Ok((control.id.clone(), value.into()))
    }

    /// Formats a bounded display label for the active model and its co-located controls.
    pub(crate) fn summary_label(&self) -> Option<String> {
        let selected_name = |control: &ValidatedControl| -> Option<String> {
            control
                .options
                .iter()
                .find(|entry| entry.value == control.current_value)
                .map(|entry| entry.name.trim())
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
        };
        let primary = self
            ._controls
            .iter()
            .find(|control| control.id == "model")
            .and_then(selected_name)?;
        let mut parts = vec![primary];
        for control in &self._controls {
            if control.id == "model" {
                continue;
            }
            if control.group.as_deref() == Some("model")
                && let Some(label) = selected_name(control)
            {
                parts.push(label);
            }
        }
        Some(parts.join(" · "))
    }
}

fn _validate(select: &ProviderSelect) -> Option<ValidatedControl> {
    if !_valid(&select.id, 128) || select.id.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some(LocalizedText::Literal(title)) = &select.title
        && !_valid(title, 128)
    {
        return None;
    }
    if let Some(group) = &select.group
        && (!_valid(group, 128) || group.chars().any(char::is_whitespace))
    {
        return None;
    }
    if select.options.is_empty() || select.options.len() > 128 {
        return None;
    }
    if select.presentation == Some(ConversationSelectPresentation::Toggle)
        && select.options.len() != 2
    {
        return None;
    }
    let mut seen_values = HashSet::with_capacity(select.options.len());
    let mut current_present = false;
    for entry in &select.options {
        if !_valid(&entry.value, 128)
            || entry.value.chars().any(char::is_whitespace)
            || !_valid(&entry.name, 128)
            || !seen_values.insert(entry.value.as_str())
        {
            return None;
        }
        if let Some(group) = &entry.group
            && !_valid(group, 128)
        {
            return None;
        }
        if entry.value == select.current_value {
            current_present = true;
        }
    }
    if !current_present {
        return None;
    }
    Some(ValidatedControl {
        id: select.id.clone(),
        title: select.title.clone(),
        presentation: select.presentation,
        group: select.group.clone(),
        current_value: select.current_value.clone(),
        options: select.options.clone()
    })
}

fn _default_title(control_id: &str) -> LocalizedText {
    match control_id {
        "model" => "Model".into(),
        other => other.to_owned().into()
    }
}

fn _valid(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "../tests/ChatControls.rs"]
mod tests;
