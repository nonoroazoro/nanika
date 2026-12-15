use crate::{
    ProviderAccount, ProviderChoice, ProviderMode, ProviderModes, ProviderPrompt, ProviderSelect,
    adapter_support::{self, EncodedPromptPart}
};
use nanika_protocol::{ConversationSelectPresentation, ViewMetadata};
use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) const MAX_COMMANDS: usize = 512;

const MODES: [(&str, &str, &str); 5] = [
    (
        "default",
        "Default",
        "Ask for confirmation before running commands or editing files."
    ),
    (
        "acceptEdits",
        "Accept edits",
        "Approve file edits automatically; ask before running commands."
    ),
    (
        "plan",
        "Plan",
        "Explore and plan changes without modifying files or running commands."
    ),
    (
        "auto",
        "Auto",
        "Automatically classify and approve safe edits and commands."
    ),
    (
        "bypassPermissions",
        "Bypass permissions",
        "Skip permission prompts for tool calls in this session."
    )
];

/// Strictly validates Claude Code session identifiers against path traversal and option injection.
pub(super) fn is_valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(super) fn control_request(request_id: &str, request: Value) -> Value {
    json!({
        "type": "control_request",
        "request_id": request_id,
        "request": request
    })
}

pub(super) fn control_response_success(request_id: &str, response: Value) -> Value {
    json!({
        "type": "control_response",
        "response": {
            "subtype": "success",
            "request_id": request_id,
            "response": response
        }
    })
}

pub(super) fn control_response_error(request_id: &str, error: &str) -> Value {
    json!({
        "type": "control_response",
        "response": {
            "subtype": "error",
            "request_id": request_id,
            "error": error
        }
    })
}

pub(super) fn user_message(prompt: &ProviderPrompt, session_id: Option<&str>) -> Value {
    let parts = adapter_support::encode_prompt_parts(prompt, true);
    let has_image = parts
        .iter()
        .any(|part| matches!(part, EncodedPromptPart::Image { .. }));

    let content = if has_image {
        let blocks = parts
            .into_iter()
            .map(|part| match part {
                EncodedPromptPart::Text(text) => json!({"type": "text", "text": text}),
                EncodedPromptPart::Image { media_type, data } => json!({
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": media_type,
                        "data": data
                    }
                })
            })
            .collect();
        Value::Array(blocks)
    } else {
        let joined = parts
            .into_iter()
            .filter_map(|part| match part {
                EncodedPromptPart::Text(text) => Some(text),
                EncodedPromptPart::Image { .. } => None
            })
            .collect::<Vec<_>>()
            .join("");
        Value::String(joined)
    };

    match session_id {
        Some(session_id) => json!({
            "type": "user",
            "session_id": session_id,
            "message": {
                "role": "user",
                "content": content
            }
        }),
        None => json!({
            "type": "user",
            "message": {
                "role": "user",
                "content": content
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ClaudeModelSpec {
    pub value: String,
    pub resolved_model: Option<String>,
    pub name: String,
    pub supports_effort: bool,
    pub supported_efforts: Vec<String>
}

pub(super) fn parse_model_specs(init: &Value) -> Vec<ClaudeModelSpec> {
    let Some(entries) = init.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut specs = Vec::new();
    for entry in entries {
        let Some(value) = entry.get("value").and_then(Value::as_str) else {
            continue;
        };
        let Some(name) = entry.get("displayName").and_then(Value::as_str) else {
            continue;
        };
        if !_valid_choice(value)
            || value.chars().any(char::is_whitespace)
            || !_valid_choice(name)
            || !seen.insert(value.to_owned())
        {
            continue;
        }
        let resolved_model = _non_empty_str(entry, "resolvedModel")
            .filter(|val| _valid_choice(val))
            .map(str::to_owned);
        let supports_effort = entry
            .get("supportsEffort")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut seen_efforts = HashSet::new();
        let mut supported_efforts = Vec::new();
        if let Some(levels) = entry.get("supportedEffortLevels").and_then(Value::as_array) {
            for level in levels.iter().take(16) {
                if let Some(level) = level.as_str()
                    && _valid_choice(level)
                    && !level.chars().any(char::is_whitespace)
                    && seen_efforts.insert(level.to_owned())
                {
                    supported_efforts.push(level.to_owned());
                }
            }
        }
        specs.push(ClaudeModelSpec {
            value: value.into(),
            resolved_model,
            name: name.into(),
            supports_effort,
            supported_efforts
        });
        if specs.len() >= 128 {
            break;
        }
    }
    specs
}

pub(super) fn default_model_value(specs: &[ClaudeModelSpec]) -> Option<String> {
    specs
        .iter()
        .find(|spec| spec.value == "default")
        .or_else(|| specs.first())
        .map(|spec| spec.value.clone())
}

pub(super) fn parse_effective_effort(
    settings_response: &Value,
    resolved_model: Option<&str>
) -> Option<String> {
    let effective = settings_response.get("effective")?;
    if let Some(resolved) = resolved_model
        && let Some(level) = effective
            .get("modelSettings")
            .and_then(|models| models.get(resolved))
            .and_then(|entry| _non_empty_str(entry, "effortLevel"))
            .filter(|val| _valid_choice(val) && !val.chars().any(char::is_whitespace))
    {
        return Some(level.to_owned());
    }
    _non_empty_str(effective, "effortLevel")
        .filter(|val| _valid_choice(val) && !val.chars().any(char::is_whitespace))
        .map(str::to_owned)
}

pub(super) fn build_controls(
    specs: &[ClaudeModelSpec],
    current_model: Option<&str>,
    current_effort: Option<&str>
) -> Vec<ProviderSelect> {
    if specs.is_empty() {
        return Vec::new();
    }
    let Some(active_model) = current_model
        .filter(|val| specs.iter().any(|spec| spec.value == *val))
        .map(str::to_owned)
        .or_else(|| default_model_value(specs))
    else {
        return Vec::new();
    };

    let options = specs
        .iter()
        .map(|spec| ProviderChoice::new(spec.value.clone(), spec.name.clone()))
        .collect();

    let mut controls = vec![
        ProviderSelect::new("model", active_model.clone(), options)
            .title("Model")
            .presentation(ConversationSelectPresentation::Select)
            .group("model"),
    ];

    if let Some(spec) = specs.iter().find(|spec| spec.value == active_model)
        && spec.supports_effort
        && !spec.supported_efforts.is_empty()
    {
        let active_effort = current_effort
            .filter(|val| spec.supported_efforts.iter().any(|level| level == val))
            .map(str::to_owned)
            .or_else(|| {
                spec.supported_efforts
                    .iter()
                    .find(|level| level.as_str() == "high")
                    .cloned()
            })
            .unwrap_or_else(|| spec.supported_efforts[0].clone());
        let effort_options = spec
            .supported_efforts
            .iter()
            .map(|level| ProviderChoice::new(level, adapter_support::effort_display_name(level)))
            .collect();
        controls.push(
            ProviderSelect::new("effort", active_effort, effort_options)
                .title("Effort")
                .presentation(ConversationSelectPresentation::Scale)
                .group("model")
        );
    }

    controls
}

pub(super) fn parse_modes(current_mode: Option<&str>) -> ProviderModes {
    let current = current_mode
        .filter(|candidate| MODES.iter().any(|(id, _, _)| id == candidate))
        .unwrap_or("default");
    let available = MODES
        .iter()
        .map(|(id, name, description)| ProviderMode::new(*id, *name).description(*description))
        .collect();
    ProviderModes::new(current, available)
}

pub(super) fn parse_commands(source: &Value) -> Vec<String> {
    let Some(commands) = source
        .get("commands")
        .or_else(|| source.get("slash_commands"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut parsed = Vec::new();
    let mut seen = HashSet::new();
    for entry in commands {
        if parsed.len() >= MAX_COMMANDS {
            break;
        }
        let (raw_name, has_args) = match entry {
            Value::String(name) => (name.as_str(), false),
            Value::Object(map) => {
                let Some(name) = map.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let hint = map
                    .get("argumentHint")
                    .and_then(Value::as_str)
                    .is_some_and(|hint| !hint.trim().is_empty());
                (name, hint)
            }
            _ => continue
        };
        if let Some((name, formatted)) = adapter_support::sanitize_native_command(
            raw_name,
            &["clear", "resume", "permissions"],
            has_args
        ) && seen.insert(name)
        {
            parsed.push(formatted);
        }
    }
    parsed
}

pub(super) fn parse_account(init: &Value) -> ProviderAccount {
    let Some(account) = init.get("account").filter(|value| value.is_object()) else {
        return ProviderAccount::Unknown;
    };
    if let Some(email) = _non_empty_str(account, "email") {
        return ProviderAccount::Known(email.into());
    }
    if let Some(org) = _non_empty_str(account, "organization") {
        return ProviderAccount::Known(org.into());
    }
    if let Some(sub) = _non_empty_str(account, "subscriptionType") {
        return ProviderAccount::Known(sub.into());
    }
    let token_source = _non_empty_str(account, "tokenSource").filter(|src| *src != "none");
    let api_key_source = _non_empty_str(account, "apiKeySource").filter(|src| *src != "none");
    if token_source.is_some() || api_key_source.is_some() {
        return ProviderAccount::Known("Claude".into());
    }
    ProviderAccount::SignInRequired
}

pub(super) fn policy_metadata(mode_id: &str) -> Vec<ViewMetadata> {
    let value = MODES
        .iter()
        .find(|(id, _, _)| *id == mode_id)
        .map(|(_, name, _)| *name)
        .unwrap_or(mode_id);
    adapter_support::approval_policy_metadata(value)
}

fn _non_empty_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn _valid_choice(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 128 && !text.chars().any(char::is_control)
}
