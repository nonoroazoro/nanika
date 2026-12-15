use crate::{ProviderChoice, ProviderMode, ProviderModes, ProviderSelect};
use nanika_protocol::ConversationSelectPresentation;
use serde_json::{Value, json};
use std::collections::HashSet;

const ORCHESTRATOR_OPTION_ID: &str = "__orchestrator__";

pub(super) struct AcpResponseUpdate {
    pub changed: bool,
    pub model_updated: bool,
    pub modes_updated: bool
}

#[derive(Clone, Default)]
pub(super) struct AcpConfigState {
    pub raw_model: Option<ProviderSelect>,
    pub model_config_id: Option<String>,
    pub model_via_config_option: bool,
    pub last_orchestrator_model: Option<String>,
    pub extra_configs: Vec<ProviderSelect>,
    pub modes: Option<ProviderModes>,
    pub mode_config_id: Option<String>
}

pub(super) enum AcpPendingControl {
    Model { native_value: String },
    Extra { config_id: String, value: String },
    Mode { mode: String }
}

pub(super) struct ParsedModes {
    pub modes: ProviderModes,
    pub mode_config_id: Option<String>
}

impl AcpConfigState {
    pub(super) fn apply_response(&mut self, payload: &Value) -> AcpResponseUpdate {
        let mut changed = false;
        let mut parsed_model_from_config = false;
        if let Some(config_options) = payload.get("configOptions").and_then(Value::as_array) {
            let mut next_extra = Vec::new();
            let mut seen_extra_ids = HashSet::new();
            for entry in config_options {
                let kind = entry.get("type").and_then(Value::as_str);
                if kind.is_some_and(|kind| kind != "select") {
                    continue;
                }
                let id = entry.get("id").and_then(Value::as_str);
                let category = entry.get("category").and_then(Value::as_str);
                if id == Some("mode") || category == Some("mode") {
                    continue;
                }
                if id == Some("model") || category == Some("model") {
                    if let Some(select) = _parse_config_option_select(entry) {
                        self.model_config_id = Some(select.id.clone());
                        if _orchestrator_variants(&select)
                            .iter()
                            .any(|(choice, _)| choice.value == select.current_value)
                        {
                            self.last_orchestrator_model = Some(select.current_value.clone());
                        }
                        self.raw_model = Some(select);
                        self.model_via_config_option = true;
                        parsed_model_from_config = true;
                        changed = true;
                    }
                    continue;
                }
                if next_extra.len() < 5
                    && let Some(mut select) = _parse_config_option_select(entry)
                    && !matches!(select.id.as_str(), "composer" | "rename")
                    && seen_extra_ids.insert(select.id.clone())
                {
                    select.group = Some("model".into());
                    if id == Some("thought_level") || category == Some("thought_level") {
                        if select.title.is_none() {
                            select.title = Some("Effort".into());
                        }
                        select.presentation = Some(ConversationSelectPresentation::Scale);
                    } else {
                        select.presentation = Some(if select.options.len() <= 4 {
                            ConversationSelectPresentation::Segmented
                        } else {
                            ConversationSelectPresentation::Select
                        });
                    }
                    next_extra.push(select);
                }
            }
            if self.extra_configs != next_extra {
                self.extra_configs = next_extra;
                changed = true;
            }
        }
        let mut parsed_legacy_model = false;
        if !parsed_model_from_config && let Some(legacy_model) = _parse_legacy_models(payload) {
            if _orchestrator_variants(&legacy_model)
                .iter()
                .any(|(choice, _)| choice.value == legacy_model.current_value)
            {
                self.last_orchestrator_model = Some(legacy_model.current_value.clone());
            }
            self.raw_model = Some(legacy_model);
            self.model_config_id = None;
            self.model_via_config_option = false;
            parsed_legacy_model = true;
            changed = true;
        }
        let mut parsed_modes_from_reply = false;
        if let Some(parsed_modes) = parse_modes(payload) {
            self.modes = Some(parsed_modes.modes);
            self.mode_config_id = parsed_modes.mode_config_id;
            parsed_modes_from_reply = true;
            changed = true;
        }
        AcpResponseUpdate {
            changed,
            model_updated: parsed_model_from_config || parsed_legacy_model,
            modes_updated: parsed_modes_from_reply
        }
    }

    pub(super) fn apply_control_reply(&mut self, control: AcpPendingControl, reply: &Value) {
        let had_config_options = reply
            .get("configOptions")
            .and_then(Value::as_array)
            .is_some();
        let update = self.apply_response(reply);
        match control {
            AcpPendingControl::Model { native_value } => {
                if !update.model_updated {
                    self._apply_fallback_config("model", &native_value);
                }
            }
            AcpPendingControl::Extra { config_id, value } => {
                if !had_config_options {
                    self._apply_fallback_config(&config_id, &value);
                }
            }
            AcpPendingControl::Mode { mode } => {
                if !update.modes_updated
                    && self
                        .modes
                        .as_ref()
                        .is_some_and(|modes| modes.available_modes.iter().any(|m| m.id == mode))
                    && let Some(modes) = self.modes.as_mut()
                {
                    modes.current_mode_id = mode;
                }
            }
        }
    }

    pub(super) fn resolve_config_rpc(
        &self,
        session_id: &str,
        config_id: &str,
        value: &str
    ) -> Result<(&'static str, Value, AcpPendingControl), &'static str> {
        let (method, params, pending) = match config_id {
            "model" => {
                let raw = self
                    .raw_model
                    .as_ref()
                    .ok_or("Model choice is unavailable.")?;
                let native_value = if value == ORCHESTRATOR_OPTION_ID
                    && self._has_folded_orchestrator()
                {
                    let variants = _orchestrator_variants(raw);
                    self.last_orchestrator_model
                        .as_ref()
                        .filter(|saved| variants.iter().any(|(choice, _)| &choice.value == *saved))
                        .cloned()
                        .or_else(|| variants.first().map(|(choice, _)| choice.value.clone()))
                        .ok_or("Model choice is unavailable.")?
                } else {
                    if !raw.options.iter().any(|choice| choice.value == value) {
                        return Err("Model choice is unavailable.");
                    }
                    value.to_owned()
                };
                self._build_model_rpc(session_id, native_value)
            }
            "executor" if self._has_folded_orchestrator() => {
                let raw = self
                    .raw_model
                    .as_ref()
                    .ok_or("Executor choice is unavailable.")?;
                if !_orchestrator_variants(raw)
                    .iter()
                    .any(|(choice, _)| choice.value == value)
                {
                    return Err("Executor choice is unavailable.");
                }
                self._build_model_rpc(session_id, value.to_owned())
            }
            _ => {
                let extra = self
                    .extra_configs
                    .iter()
                    .find(|extra| extra.id == config_id)
                    .ok_or("Configuration option is unavailable.")?;
                if !extra.options.iter().any(|choice| choice.value == value) {
                    return Err("Configuration choice is unavailable.");
                }
                let cid = extra.id.clone();
                let val = value.to_owned();
                (
                    "session/set_config_option",
                    json!({
                        "sessionId": session_id,
                        "configId": cid,
                        "value": val
                    }),
                    AcpPendingControl::Extra {
                        config_id: cid,
                        value: val
                    }
                )
            }
        };
        Ok((method, params, pending))
    }

    pub(super) fn resolve_mode_rpc(
        &self,
        session_id: &str,
        mode_id: &str
    ) -> Result<(&'static str, Value, AcpPendingControl), &'static str> {
        if !self
            .modes
            .as_ref()
            .is_some_and(|modes| modes.available_modes.iter().any(|mode| mode.id == mode_id))
        {
            return Err("Execution mode is unavailable.");
        }
        let pending = AcpPendingControl::Mode {
            mode: mode_id.to_owned()
        };
        let call = if let Some(config_id) = &self.mode_config_id {
            (
                "session/set_config_option",
                json!({
                    "sessionId": session_id,
                    "configId": config_id,
                    "value": mode_id
                }),
                pending
            )
        } else {
            (
                "session/set_mode",
                json!({
                    "sessionId": session_id,
                    "modeId": mode_id
                }),
                pending
            )
        };
        Ok(call)
    }

    fn _build_model_rpc(
        &self,
        session_id: &str,
        native_value: String
    ) -> (&'static str, Value, AcpPendingControl) {
        if self.model_via_config_option {
            (
                "session/set_config_option",
                json!({
                    "sessionId": session_id,
                    "configId": self.model_config_id.as_deref().unwrap_or("model"),
                    "value": native_value
                }),
                AcpPendingControl::Model { native_value }
            )
        } else {
            (
                "session/set_model",
                json!({
                    "sessionId": session_id,
                    "modelId": native_value
                }),
                AcpPendingControl::Model { native_value }
            )
        }
    }

    fn _apply_fallback_config(&mut self, config_id: &str, value: &str) {
        if config_id == "model" {
            if let Some(model) = self.raw_model.as_mut()
                && model.options.iter().any(|choice| choice.value == value)
            {
                model.current_value = value.into();
                if _orchestrator_variants(model)
                    .iter()
                    .any(|(choice, _)| choice.value == value)
                {
                    self.last_orchestrator_model = Some(value.into());
                }
            }
        } else if let Some(extra) = self
            .extra_configs
            .iter_mut()
            .find(|extra| extra.id == config_id)
            && extra.options.iter().any(|choice| choice.value == value)
        {
            extra.current_value = value.into();
        }
    }

    pub(super) fn controls(&self) -> Vec<ProviderSelect> {
        let mut controls = Vec::new();
        if let Some(raw) = &self.raw_model {
            if self._has_folded_orchestrator() {
                let variants = _orchestrator_variants(raw);
                let mut folded_options = Vec::with_capacity(raw.options.len());
                let mut pushed_orchestrator = false;
                for choice in &raw.options {
                    if _orchestrator_variant(&choice.name).is_some() {
                        if !pushed_orchestrator {
                            pushed_orchestrator = true;
                            folded_options.push(ProviderChoice {
                                value: ORCHESTRATOR_OPTION_ID.into(),
                                name: "Orchestrator".into(),
                                group: Some("Orchestrator".into())
                            });
                        }
                    } else {
                        folded_options.push(choice.clone());
                    }
                }
                let active_orchestrator = variants
                    .iter()
                    .any(|(choice, _)| choice.value == raw.current_value);
                let current_model = if active_orchestrator {
                    ORCHESTRATOR_OPTION_ID.into()
                } else {
                    raw.current_value.clone()
                };
                let mut model = ProviderSelect::new("model", current_model, folded_options)
                    .presentation(ConversationSelectPresentation::Select)
                    .group("model");
                model.title = Some(raw.title.clone().unwrap_or_else(|| "Model".into()));
                controls.push(model);
                if active_orchestrator {
                    let variant_options: Vec<ProviderChoice> = variants
                        .iter()
                        .map(|(choice, variant)| {
                            ProviderChoice::new(choice.value.clone(), (*variant).to_owned())
                        })
                        .collect();
                    let presentation = if variant_options.len() <= 4 {
                        ConversationSelectPresentation::Segmented
                    } else {
                        ConversationSelectPresentation::Select
                    };
                    let mut executor =
                        ProviderSelect::new("executor", raw.current_value.clone(), variant_options)
                            .presentation(presentation)
                            .group("model");
                    executor.title = Some("Executor".into());
                    controls.push(executor);
                }
            } else {
                let mut model =
                    ProviderSelect::new("model", raw.current_value.clone(), raw.options.clone())
                        .presentation(ConversationSelectPresentation::Select)
                        .group("model");
                model.title = Some(raw.title.clone().unwrap_or_else(|| "Model".into()));
                controls.push(model);
            }
        }
        controls.extend(self.extra_configs.iter().cloned());
        controls
    }

    fn _has_folded_orchestrator(&self) -> bool {
        !self
            .extra_configs
            .iter()
            .any(|extra| extra.id == "executor")
            && self.raw_model.as_ref().is_some_and(|raw| {
                _orchestrator_variants(raw).len() >= 2
                    && !raw
                        .options
                        .iter()
                        .any(|choice| choice.value == ORCHESTRATOR_OPTION_ID)
            })
    }
}

pub(super) fn parse_modes(result: &Value) -> Option<ParsedModes> {
    if let Some(modes) = result.get("modes").filter(|value| value.is_object())
        && let Some(available) = modes.get("availableModes").and_then(Value::as_array)
    {
        let mut seen = HashSet::new();
        let mut parsed = Vec::new();
        for entry in available {
            let Some(id) = entry.get("id").and_then(Value::as_str) else {
                continue;
            };
            let Some(cleaned_name) = entry
                .get("name")
                .and_then(Value::as_str)
                .and_then(_clean_label)
            else {
                continue;
            };
            if !_valid_id(id) || !seen.insert(id.to_owned()) {
                continue;
            }
            let mut mode = ProviderMode::new(id, cleaned_name);
            if let Some(description) = entry
                .get("description")
                .and_then(Value::as_str)
                .map(_sanitize_description)
                .filter(|text| !text.is_empty())
            {
                mode = mode.description(description);
            }
            parsed.push(mode);
            if parsed.len() >= 128 {
                break;
            }
        }
        if !parsed.is_empty() {
            let current = modes
                .get("currentModeId")
                .and_then(Value::as_str)
                .filter(|id| parsed.iter().any(|mode| mode.id == *id))
                .map(str::to_owned)
                .unwrap_or_else(|| parsed[0].id.clone());
            return Some(ParsedModes {
                modes: _cap_modes_retaining_current(parsed, &current),
                mode_config_id: None
            });
        }
    }
    let config_options = result.get("configOptions").and_then(Value::as_array)?;
    for entry in config_options {
        let id = entry.get("id").and_then(Value::as_str);
        let category = entry.get("category").and_then(Value::as_str);
        if (id == Some("mode") || category == Some("mode"))
            && entry
                .get("type")
                .and_then(Value::as_str)
                .is_none_or(|kind| kind == "select")
        {
            let Some(select) = _parse_config_option_select(entry) else {
                continue;
            };
            let config_id = select.id;
            let current = select.current_value;
            let available: Vec<_> = select
                .options
                .into_iter()
                .map(|choice| ProviderMode::new(choice.value, choice.name))
                .collect();
            return Some(ParsedModes {
                modes: _cap_modes_retaining_current(available, &current),
                mode_config_id: Some(config_id)
            });
        }
    }
    None
}

fn _orchestrator_variant(name: &str) -> Option<&str> {
    name.strip_prefix("Orchestrator (")
        .and_then(|rest| rest.strip_suffix(')'))
        .map(str::trim)
        .filter(|variant| !variant.is_empty())
}

fn _orchestrator_variants(raw: &ProviderSelect) -> Vec<(&ProviderChoice, &str)> {
    raw.options
        .iter()
        .filter_map(|choice| _orchestrator_variant(&choice.name).map(|variant| (choice, variant)))
        .collect()
}

fn _parse_legacy_models(result: &Value) -> Option<ProviderSelect> {
    let models = result.get("models")?;
    let available = models.get("availableModels")?.as_array()?;
    let mut seen = HashSet::new();
    let mut choices = Vec::new();
    for entry in available {
        if let (Some(value), Some(cleaned_name)) = (
            entry.get("modelId").and_then(Value::as_str),
            entry
                .get("name")
                .and_then(Value::as_str)
                .and_then(_clean_label)
        ) && _valid_id(value)
            && seen.insert(value.to_owned())
        {
            choices.push(ProviderChoice::new(value, cleaned_name));
        }
        if choices.len() >= 128 {
            break;
        }
    }
    let current_value = models
        .get("currentModelId")
        .and_then(Value::as_str)
        .filter(|current| choices.iter().any(|choice| choice.value == *current))
        .map(str::to_owned)
        .or_else(|| choices.first().map(|choice| choice.value.clone()))?;
    Some(ProviderSelect::new("model", current_value, choices))
}

fn _cap_modes_retaining_current(mut available: Vec<ProviderMode>, current: &str) -> ProviderModes {
    if available.len() > 32 {
        let current_mode = available.iter().position(|mode| mode.id == current);
        if let Some(pos) = current_mode
            && pos >= 32
        {
            let retained = available.swap_remove(pos);
            available.truncate(31);
            available.push(retained);
        } else {
            available.truncate(32);
        }
    }
    ProviderModes::new(current, available)
}

fn _parse_config_option_select(entry: &Value) -> Option<ProviderSelect> {
    let id = entry.get("id").and_then(Value::as_str)?;
    if !_valid_id(id) {
        return None;
    }
    let options = entry.get("options")?.as_array()?;
    let mut seen = HashSet::new();
    let mut choices = Vec::new();
    _collect_select_choices(options, &mut seen, &mut choices);
    let current_value = entry
        .get("currentValue")
        .and_then(Value::as_str)
        .filter(|current| choices.iter().any(|choice| choice.value == *current))
        .map(str::to_owned)
        .or_else(|| choices.first().map(|choice| choice.value.clone()))?;
    let mut select = ProviderSelect::new(id, current_value, choices);
    if let Some(name) = entry
        .get("name")
        .and_then(Value::as_str)
        .and_then(_clean_label)
    {
        select = select.title(name);
    }
    Some(select)
}

fn _collect_select_choices(
    entries: &[Value],
    seen: &mut HashSet<String>,
    choices: &mut Vec<ProviderChoice>
) {
    for item in entries {
        if choices.len() >= 128 {
            break;
        }
        if let Some(nested) = item.get("options").and_then(Value::as_array) {
            _collect_select_choices(nested, seen, choices);
            continue;
        }
        if let (Some(value), Some(cleaned_name)) = (
            item.get("value").and_then(Value::as_str),
            item.get("name")
                .and_then(Value::as_str)
                .and_then(_clean_label)
        ) && _valid_id(value)
            && seen.insert(value.to_owned())
        {
            choices.push(ProviderChoice::new(value, cleaned_name));
        }
    }
}

fn _valid_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && !text.chars().any(|ch| ch.is_control() || ch.is_whitespace())
}

fn _clean_label(text: &str) -> Option<String> {
    let cleaned = text
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::new();
    for ch in trimmed.chars() {
        if out.len() + ch.len_utf8() > 128 {
            break;
        }
        out.push(ch);
    }
    let final_trimmed = out.trim();
    (!final_trimmed.is_empty()).then(|| final_trimmed.to_owned())
}

fn _sanitize_description(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .take(512)
        .collect::<String>()
        .trim()
        .to_owned()
}
