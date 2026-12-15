use super::{CodexConnection, session::exchange, updates};
use futures_lite::io::{AsyncRead, AsyncWrite};
use nanika_extension_chat::{ProviderChoice, ProviderSelect};
use nanika_protocol::ConversationSelectPresentation;
use serde_json::{Value, json};
use std::{collections::HashSet, io};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CodexModelSpec {
    pub id: String,
    pub name: String,
    pub efforts: Vec<ProviderChoice>,
    pub default_effort: Option<String>
}

pub(super) async fn load<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    connection: &mut CodexConnection<R, W>,
    request: &mut u32
) -> io::Result<(Vec<CodexModelSpec>, Option<String>)> {
    let mut models = Vec::new();
    let mut default = None;
    let mut seen = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..4 {
        if !cursors.insert(cursor.clone()) {
            return Err(io::Error::other("Native model cursor did not advance."));
        }
        let page = exchange(
            connection,
            request,
            "model/list",
            json!({"limit": 32, "cursor": cursor, "includeHidden": false})
        )
        .await?;
        let entries = page
            .get("data")
            .and_then(Value::as_array)
            .filter(|entries| entries.len() <= 32)
            .ok_or_else(|| io::Error::other("Invalid native model page."))?;
        for entry in entries {
            if entry.get("hidden").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let model = updates::identifier(entry, "model")?;
            if model.chars().any(char::is_whitespace) {
                continue;
            }
            let name = updates::identifier(entry, "displayName")?;
            if entry.get("isDefault").and_then(Value::as_bool) == Some(true) {
                default = Some(model.to_owned());
            }
            if seen.insert(model.to_owned()) {
                let efforts = _parse_efforts(entry);
                let default_effort = entry
                    .get("defaultReasoningEffort")
                    .and_then(Value::as_str)
                    .filter(|effort| efforts.iter().any(|choice| choice.value == *effort))
                    .map(str::to_owned)
                    .or_else(|| efforts.first().map(|choice| choice.value.clone()));
                models.push(CodexModelSpec {
                    id: model.into(),
                    name: name.into(),
                    efforts,
                    default_effort
                });
            }
        }
        cursor = match page.get("nextCursor") {
            None | Some(Value::Null) => None,
            Some(Value::String(value))
                if !value.is_empty()
                    && value.len() <= 4096
                    && !value.chars().any(char::is_control) =>
            {
                Some(value.clone())
            }
            _ => return Err(io::Error::other("Invalid native model cursor."))
        };
        if cursor.is_none() {
            return Ok((models, default));
        }
    }
    Err(io::Error::other(
        "Native model catalog exceeded its page limit."
    ))
}

pub(super) fn build_controls(
    specs: &[CodexModelSpec],
    current_model: &str,
    native_model: Option<&str>,
    current_effort: Option<&str>
) -> Vec<ProviderSelect> {
    let mut model_choices: Vec<ProviderChoice> = specs
        .iter()
        .map(|spec| ProviderChoice::new(spec.id.clone(), spec.name.clone()))
        .collect();
    for custom in [native_model, Some(current_model)].into_iter().flatten() {
        if !model_choices.iter().any(|choice| choice.value == custom) {
            model_choices.insert(0, ProviderChoice::new(custom, custom));
        }
    }
    // The bounded picker retains the current and native custom models even when absent from catalog.
    if model_choices.len() > 128 {
        let mut overflow_pinned = Vec::new();
        for pinned in [native_model, Some(current_model)].into_iter().flatten() {
            if let Some(pos) = model_choices
                .iter()
                .position(|choice| choice.value == pinned)
                && pos >= 128
            {
                overflow_pinned.push(pinned);
            }
        }
        for pinned in overflow_pinned {
            if let Some(pos) = model_choices
                .iter()
                .position(|choice| choice.value == pinned)
                && pos >= 128
                && let Some(evict) = (0..128).rev().find(|&index| {
                    let value = model_choices[index].value.as_str();
                    value != current_model && native_model != Some(value)
                })
            {
                let item = model_choices.remove(pos);
                model_choices.remove(evict);
                model_choices.insert(0, item);
            }
        }
        model_choices.truncate(128);
    }

    let mut controls = vec![
        ProviderSelect::new("model", current_model, model_choices)
            .title("Model")
            .presentation(ConversationSelectPresentation::Select)
            .group("model"),
    ];

    if let Some(spec) = specs.iter().find(|spec| spec.id == current_model)
        && !spec.efforts.is_empty()
    {
        let selected_effort = current_effort
            .filter(|effort| spec.efforts.iter().any(|choice| choice.value == *effort))
            .map(str::to_owned)
            .or_else(|| spec.default_effort.clone())
            .unwrap_or_else(|| spec.efforts[0].value.clone());
        controls.push(
            ProviderSelect::new("effort", selected_effort, spec.efforts.clone())
                .title("Effort")
                .presentation(ConversationSelectPresentation::Scale)
                .group("model")
        );
    }

    controls
}

fn _parse_efforts(entry: &Value) -> Vec<ProviderChoice> {
    let Some(items) = entry
        .get("supportedReasoningEfforts")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut efforts = Vec::new();
    for item in items.iter().take(16) {
        let Ok(effort) = updates::identifier(item, "reasoningEffort") else {
            continue;
        };
        if effort.chars().any(char::is_whitespace) || !seen.insert(effort.to_owned()) {
            continue;
        }
        efforts.push(ProviderChoice::new(
            effort,
            crate::adapter_support::effort_display_name(effort)
        ));
    }
    efforts
}
