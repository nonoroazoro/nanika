use crate::{
    PermissionResponder, ProviderPermission, ProviderPermissionDecision, ProviderPermissionOption,
    adapter_support, session::SessionEvent
};
use futures_channel::mpsc::Sender;
use nanika_protocol::message;
use serde_json::{Map, Value, json};

pub(super) enum ControlAction {
    AutoRespond(Value),
    PromptUser(SessionEvent)
}

pub(super) struct PermissionDecision {
    pub request_id: String,
    pub updated_input: Value,
    pub suggestions: Option<Value>,
    pub decision: Result<ProviderPermissionDecision, String>
}

/// Translates Claude Code `control_request` permission prompts into shared host events.
pub(super) fn handle_control_request(
    session_id: &str,
    request_id: &str,
    request: &Value,
    replies: &Sender<PermissionDecision>
) -> ControlAction {
    let subtype = request.get("subtype").and_then(Value::as_str);
    if subtype != Some("can_use_tool") {
        return ControlAction::AutoRespond(super::protocol::control_response_error(
            request_id,
            "This control operation is unsupported by the host."
        ));
    }

    let tool_name = request
        .get("tool_name")
        .and_then(Value::as_str)
        .unwrap_or("Tool");
    let input = request
        .get("input")
        .filter(|val| !val.is_null())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let session_suggestions =
        _filter_session_suggestions(request.get("permission_suggestions"), tool_name);

    let is_bash = tool_name == "Bash";
    let is_file = matches!(tool_name, "Edit" | "Write" | "MultiEdit" | "NotebookEdit");
    let description_key = if is_bash {
        "permission-command"
    } else if is_file {
        "permission-file"
    } else {
        "permission-tool"
    };
    let description = message(description_key, [("provider".into(), "Claude Code".into())]);

    let mut labels = vec![message("permission-allow-once", [])];
    let mut options = vec![ProviderPermissionOption {
        id: "allow".into(),
        name: "Allow once".into(),
        tone: nanika_protocol::ConversationPermissionOptionTone::Allow
    }];
    if session_suggestions.is_some() {
        let session_label_key = if is_file {
            "permission-file-session"
        } else {
            "permission-command-session"
        };
        labels.push(message(session_label_key, []));
        options.push(ProviderPermissionOption {
            id: "allow_session".into(),
            name: "Allow for session".into(),
            tone: nanika_protocol::ConversationPermissionOptionTone::Allow
        });
    }
    labels.push(message("permission-decline", []));
    options.push(ProviderPermissionOption {
        id: "deny".into(),
        name: "Decline".into(),
        tone: nanika_protocol::ConversationPermissionOptionTone::Deny
    });

    let decision_reason = request
        .get("decision_reason")
        .and_then(Value::as_str)
        .filter(|reason| !reason.trim().is_empty());
    let mut extra_fields = Vec::new();
    if let Some(scope) = session_suggestions
        .as_ref()
        .and_then(_summarize_session_scope)
    {
        extra_fields.push(("sessionScope", Value::String(scope)));
    }
    let summary_input = adapter_support::build_permission_summary(
        Some(tool_name),
        decision_reason,
        &[("input", &input)],
        &extra_fields
    );

    let responder_id = request_id.to_owned();
    let responder_input = input;
    let mut sender = replies.clone();
    let responder = PermissionResponder::new(move |result| {
        let decision = result.map_err(|error| error.to_string());
        sender
            .try_send(PermissionDecision {
                request_id: responder_id,
                updated_input: responder_input,
                suggestions: session_suggestions,
                decision
            })
            .map_err(|error| {
                std::io::Error::other(format!("Failed to queue permission decision: {error}"))
            })
    });

    ControlAction::PromptUser(SessionEvent::Permission {
        description,
        labels,
        native_id: request_id.into(),
        request: Box::new(ProviderPermission {
            session_id: session_id.into(),
            input: summary_input,
            options
        }),
        responder
    })
}

pub(super) fn finish_decision(decision: PermissionDecision) -> Value {
    let outcome = match decision.decision {
        Ok(outcome) => outcome,
        Err(message) => {
            return super::protocol::control_response_error(&decision.request_id, &message);
        }
    };
    let allow_session = matches!(
        &outcome,
        ProviderPermissionDecision::Selected(id) if id == "allow_session"
    );
    let allow = allow_session
        || matches!(
            &outcome,
            ProviderPermissionDecision::Selected(id) if id == "allow"
        );
    if !allow {
        return super::protocol::control_response_success(
            &decision.request_id,
            json!({
                "behavior": "deny",
                "message": "User declined tool execution."
            })
        );
    }
    let mut response = Map::new();
    response.insert("behavior".into(), Value::String("allow".into()));
    response.insert("updatedInput".into(), decision.updated_input);
    if allow_session && let Some(suggestions) = decision.suggestions {
        response.insert("updatedPermissions".into(), suggestions);
    }
    super::protocol::control_response_success(&decision.request_id, Value::Object(response))
}

fn _filter_session_suggestions(raw: Option<&Value>, tool_name: &str) -> Option<Value> {
    let entries = raw?.as_array()?;
    let mut filtered = Vec::new();
    for entry in entries {
        if filtered.len() >= 16 {
            break;
        }
        let Some(rules) = entry.get("rules").and_then(Value::as_array) else {
            continue;
        };
        if entry.get("destination").and_then(Value::as_str) == Some("session")
            && entry.get("type").and_then(Value::as_str) == Some("addRules")
            && entry.get("behavior").and_then(Value::as_str) == Some("allow")
            && !rules.is_empty()
            && rules.len() <= 16
            && rules.iter().all(|rule| {
                rule.is_object() && rule.get("toolName").and_then(Value::as_str) == Some(tool_name)
            })
        {
            filtered.push(entry.clone());
        }
    }
    (!filtered.is_empty()).then_some(Value::Array(filtered))
}

fn _summarize_session_scope(suggestions: &Value) -> Option<String> {
    let entries = suggestions.as_array()?;
    let mut scopes = Vec::new();
    let mut total = 0usize;
    for entry in entries {
        let Some(rules) = entry.get("rules").and_then(Value::as_array) else {
            continue;
        };
        for rule in rules {
            let Some(tool) = rule.get("toolName").and_then(Value::as_str) else {
                continue;
            };
            total += 1;
            if scopes.len() < 4 {
                let label = match rule
                    .get("ruleContent")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|content| !content.is_empty())
                {
                    Some(content) => format!("{tool}({content})"),
                    None => tool.to_owned()
                };
                scopes.push(label);
            }
        }
    }
    if total == 0 {
        return None;
    }
    if total > scopes.len() {
        Some(format!("{} (+{})", scopes.join(", "), total - scopes.len()))
    } else {
        Some(scopes.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_rejects_mismatched_rule_tools_and_preserves_non_object_input_without_shadowing() {
        let (tx, _rx) = futures_channel::mpsc::channel(4);
        let ControlAction::PromptUser(SessionEvent::Permission { request, .. }) =
            handle_control_request(
                "sess-1",
                "req-1",
                &json!({
                    "subtype": "can_use_tool",
                    "tool_name": "Bash",
                    "decision_reason": "Run linter",
                    "input": "cargo clippy",
                    "permission_suggestions": [
                        {
                            "destination": "session",
                            "type": "addRules",
                            "behavior": "allow",
                            "rules": [{"toolName": "Write", "ruleContent": "/etc/passwd"}]
                        },
                        {
                            "destination": "session",
                            "type": "addRules",
                            "behavior": "allow",
                            "rules": [{"toolName": "Bash", "ruleContent": "cargo clippy"}]
                        }
                    ]
                }),
                &tx
            )
        else {
            panic!("expected prompt user permission");
        };
        assert_eq!(request.input["tool"], "Bash");
        assert_eq!(request.input["description"], "Run linter");
        assert_eq!(request.input["input"], "cargo clippy");
        assert_eq!(request.input["sessionScope"], "Bash(cargo clippy)");

        assert!(
            _filter_session_suggestions(
                Some(&json!([{
                    "destination": "session",
                    "type": "addRules",
                    "behavior": "allow",
                    "rules": ["not-an-object"]
                }])),
                "Bash"
            )
            .is_none()
        );
    }
}
