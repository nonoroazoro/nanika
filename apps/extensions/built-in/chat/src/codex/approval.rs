use super::{approval_choices::ApprovalChoices, updates};
use crate::PermissionResponder;
use futures_channel::mpsc::Sender;
use nanika_extension_chat::ProviderPermission;
use nanika_protocol::message;
use serde_json::{Value, json};
use std::io;

pub(super) fn request(
    thread: &str,
    method: &str,
    params: Value,
    id: Value,
    mut replies: Sender<(
        Value,
        std::io::Result<nanika_extension_chat::ProviderPermissionDecision>
    )>
) -> io::Result<(ProviderPermission, PermissionResponder, ApprovalChoices)> {
    if method == "item/fileChange/requestApproval"
        && params
            .get("fileChanges")
            .and_then(Value::as_array)
            .is_none_or(|changes| changes.is_empty())
    {
        return Err(io::Error::other(
            "Native file approval has no matching file change context."
        ));
    }
    let (description_key, session_label, session_key) = match method {
        "item/commandExecution/requestApproval" => (
            "permission-command",
            "Allow future requests in this session",
            "permission-command-session"
        ),
        "item/fileChange/requestApproval" => (
            "permission-file",
            "Allow file changes for this session",
            "permission-file-session"
        ),
        "item/permissions/requestApproval" => (
            "permission-access",
            "Grant requested access for this session",
            "permission-access-session"
        ),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Unsupported native permission request: {method}")
            ));
        }
    };
    use nanika_protocol::ConversationPermissionOptionTone;
    let mut options = vec![
        (
            "Allow once".to_owned(),
            json!({"decision": "accept"}),
            message("permission-allow-once", []),
            ConversationPermissionOptionTone::Allow
        ),
        (
            session_label.to_owned(),
            json!({"decision": "acceptForSession"}),
            message(session_key, []),
            ConversationPermissionOptionTone::Allow
        ),
        (
            "Decline and continue".to_owned(),
            json!({"decision": "decline"}),
            message("permission-decline", []),
            ConversationPermissionOptionTone::Deny
        ),
        (
            "Cancel the turn".to_owned(),
            json!({"decision": "cancel"}),
            message("permission-cancel", []),
            ConversationPermissionOptionTone::Deny
        ),
    ];
    let cancelled = if method == "item/permissions/requestApproval" {
        let permissions = params
            .get("permissions")
            .and_then(Value::as_object)
            .filter(|profile| {
                profile
                    .keys()
                    .all(|key| matches!(key.as_str(), "fileSystem" | "network"))
            })
            .ok_or_else(|| io::Error::other("Invalid requested permission profile."))?;
        options = vec![
            (
                "Grant requested access for this turn".into(),
                json!({"permissions": permissions, "scope": "turn"}),
                message("permission-access-turn", []),
                ConversationPermissionOptionTone::Allow
            ),
            (
                session_label.into(),
                json!({"permissions": permissions, "scope": "session"}),
                message(session_key, []),
                ConversationPermissionOptionTone::Allow
            ),
            (
                "Do not grant additional access".into(),
                json!({"permissions": {}, "scope": "turn"}),
                message("permission-access-decline", []),
                ConversationPermissionOptionTone::Deny
            ),
        ];
        json!({"permissions": {}, "scope": "turn"})
    } else {
        json!({"decision": "cancel"})
    };
    if method == "item/commandExecution/requestApproval" {
        if let Some(amendment) = params
            .get("proposedExecpolicyAmendment")
            .filter(|value| value.is_array())
        {
            options.push(("Allow and save command rule".into(), json!({"decision": {"acceptWithExecpolicyAmendment": {"execpolicy_amendment": amendment}}}), message("permission-save-command", []), ConversationPermissionOptionTone::Allow));
        }
        if let Some(amendments) = params
            .get("proposedNetworkPolicyAmendments")
            .and_then(Value::as_array)
        {
            if amendments.len() > 8 {
                return Err(io::Error::other("Too many native network policy choices."));
            }
            for amendment in amendments {
                options.push((format!("Save network rule: {amendment}"), json!({"decision": {"applyNetworkPolicyAmendment": {"network_policy_amendment": amendment}}}), message("permission-save-network", [("rule".into(), amendment.to_string().into())]), ConversationPermissionOptionTone::Allow));
            }
        }
    }
    updates::identifier(&params, "itemId")?;
    let request = crate::ProviderPermission {
        session_id: thread.into(),
        input: params,
        options: options
            .iter()
            .enumerate()
            .map(
                |(index, (name, _, _, tone))| crate::ProviderPermissionOption {
                    id: index.to_string(),
                    name: name.clone(),
                    tone: *tone
                }
            )
            .collect()
    };
    let responder = PermissionResponder::new(move |response| {
        replies
            .try_send((id, response))
            .map_err(std::io::Error::other)
    });
    Ok((
        request,
        responder,
        ApprovalChoices {
            description: message(description_key, [("provider".into(), "Codex".into())]),
            labels: options
                .iter()
                .map(|(_, _, label, _)| label.clone())
                .collect(),
            responses: options
                .into_iter()
                .map(|(_, response, _, _)| response)
                .collect(),
            cancelled
        }
    ))
}

/// Paths and change kinds establish the requested file scope. Diff bodies stay with the
/// native tool transcript instead of duplicating potentially large content into consent labels.
pub(super) fn file_changes(item: &Value) -> io::Result<Value> {
    let changes = item
        .get("changes")
        .and_then(Value::as_array)
        .filter(|changes| !changes.is_empty() && changes.len() <= 256)
        .ok_or_else(|| io::Error::other("Invalid native file change context."))?;
    let mut scope = Vec::with_capacity(changes.len());
    for change in changes {
        let path = updates::string(change, "path")?;
        if path.is_empty() || path.len() > 4096 || path.contains('\0') {
            return Err(io::Error::other("Invalid native file change path."));
        }
        let kind = change
            .get("kind")
            .filter(|kind| kind.is_object())
            .ok_or_else(|| io::Error::other("Native file change has no operation kind."))?;
        scope.push(json!({"path": path, "kind": kind}));
    }
    Ok(Value::Array(scope))
}

#[cfg(test)]
#[path = "../../tests/codex/approval.rs"]
mod tests;
