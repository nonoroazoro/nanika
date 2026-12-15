use super::{
    acp::{self, AcpRpcError},
    config::AcpConfigState
};
use crate::{
    PermissionResponder, ProviderMessage, ProviderPermission, ProviderPermissionDecision,
    ProviderPermissionOption, ProviderToolStatus, compact_excerpt, session::SessionEvent
};
use futures_channel::mpsc::Sender;
use nanika_protocol::{ConversationMessageRole, LocalizedText, message};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SegmentKind {
    Assistant,
    Thought,
    User
}

#[derive(Clone, Default)]
struct ToolState {
    kind: String,
    title: Option<String>,
    name: Option<String>,
    detail: Option<String>,
    status: Option<ProviderToolStatus>,
    output: String
}

/// Maps ACP `session/update` notifications into sequential [`SessionEvent`]s.
#[derive(Default)]
pub(super) struct UpdateMapper {
    _segment_seq: u64,
    _active_segment: Option<(String, SegmentKind, Option<String>)>,
    _tools: HashMap<String, ToolState>
}

pub(super) struct UpdateTarget<'a> {
    pub session_id: &'a str,
    pub replaying: bool,
    pub draft: bool,
    pub turn_id: Option<&'a str>,
    pub config: &'a mut AcpConfigState
}

pub(super) struct PermissionDecision {
    pub id: Value,
    pub decision: Result<ProviderPermissionDecision, String>
}

impl UpdateMapper {
    pub(super) fn reset(&mut self) {
        self._active_segment = None;
    }

    pub(super) fn handle_notification(
        &mut self,
        params: &Value,
        target: UpdateTarget<'_>,
        events: &impl Fn(SessionEvent) -> std::io::Result<()>
    ) -> std::io::Result<bool> {
        let UpdateTarget {
            session_id: expected_session,
            replaying,
            draft,
            turn_id,
            config
        } = target;
        if let Some(session_id) = params.get("sessionId").and_then(Value::as_str)
            && session_id != expected_session
        {
            return Ok(false);
        }
        let Some(update) = params.get("update") else {
            return Ok(false);
        };
        let Some(kind) = update.get("sessionUpdate").and_then(Value::as_str) else {
            return Ok(false);
        };
        let timestamp = crate::adapter_support::parse_timestamp(update)
            .or_else(|| crate::adapter_support::parse_timestamp(params));

        let mut turn_progress = false;
        match kind {
            "agent_message_chunk" => {
                if let Some(text) = _chunk_text(update)
                    && !text.is_empty()
                {
                    turn_progress = true;
                    let id = self._segment_id(SegmentKind::Assistant, _chunk_message_id(update));
                    let mut message =
                        ProviderMessage::new(id, ConversationMessageRole::Assistant, text);
                    message.turn_id = turn_id.map(str::to_owned);
                    message.timestamp = timestamp;
                    _publish(
                        events,
                        SessionEvent::Message {
                            session: expected_session.into(),
                            message,
                            append: true
                        }
                    )?;
                }
            }
            "agent_thought_chunk" => {
                if let Some(text) = _chunk_text(update)
                    && !text.is_empty()
                {
                    turn_progress = true;
                    let id = self._segment_id(SegmentKind::Thought, _chunk_message_id(update));
                    let mut message = ProviderMessage::new(id, ConversationMessageRole::Tool, text);
                    message.activity = true;
                    message.turn_id = turn_id.map(str::to_owned);
                    message.timestamp = timestamp;
                    _publish(
                        events,
                        SessionEvent::Message {
                            session: expected_session.into(),
                            message,
                            append: true
                        }
                    )?;
                }
            }
            "user_message_chunk" if replaying => {
                if let Some(text) = _chunk_text(update)
                    && !text.is_empty()
                {
                    let id = self._segment_id(SegmentKind::User, _chunk_message_id(update));
                    let mut message = ProviderMessage::new(id, ConversationMessageRole::User, text);
                    message.timestamp = timestamp;
                    _publish(
                        events,
                        SessionEvent::Message {
                            session: expected_session.into(),
                            message,
                            append: true
                        }
                    )?;
                }
            }
            "tool_call" | "tool_call_update" => {
                self._active_segment = None;
                if let Some(message) =
                    self._merge_tool_message(update, replaying, turn_id, timestamp)
                {
                    turn_progress = true;
                    _publish(
                        events,
                        SessionEvent::Message {
                            session: expected_session.into(),
                            message,
                            append: false
                        }
                    )?;
                }
            }
            "session_info_update" => {
                if let Some(title) = update
                    .get("title")
                    .and_then(Value::as_str)
                    .map(|text| {
                        text.chars()
                            .filter(|ch| !ch.is_control())
                            .take(256)
                            .collect::<String>()
                    })
                    .filter(|text| !text.trim().is_empty())
                {
                    turn_progress = true;
                    _publish(
                        events,
                        SessionEvent::Title {
                            session: expected_session.into(),
                            title: Some(title)
                        }
                    )?;
                }
            }
            "available_commands_update" => {
                if let Some(commands) = _parse_commands(update) {
                    _publish(events, SessionEvent::Commands(commands))?;
                }
            }
            "current_mode_update" => {
                if let Some(mode_id) = update
                    .get("currentModeId")
                    .or_else(|| update.get("modeId"))
                    .and_then(Value::as_str)
                    && let Some(active_modes) = config.modes.as_mut()
                    && active_modes
                        .available_modes
                        .iter()
                        .any(|candidate| candidate.id == mode_id)
                {
                    active_modes.current_mode_id = mode_id.into();
                    publish_configuration(expected_session, draft, config, events)?;
                }
            }
            "config_option_update" if config.apply_response(update).changed => {
                publish_configuration(expected_session, draft, config, events)?;
            }
            _ => {}
        }
        Ok(turn_progress)
    }

    fn _merge_tool_message(
        &mut self,
        update: &Value,
        replaying: bool,
        turn_id: Option<&str>,
        timestamp: Option<i64>
    ) -> Option<ProviderMessage> {
        let raw_tool_id = update
            .get("toolCallId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())?;
        let tool_id = format!("acp-tool-{raw_tool_id}");
        if self._tools.len() >= 1024 && !self._tools.contains_key(&tool_id) {
            self._tools.retain(|_, state| {
                !matches!(
                    state.status,
                    Some(ProviderToolStatus::Completed | ProviderToolStatus::Failed)
                )
            });
            if self._tools.len() >= 1024 {
                self._tools.clear();
            }
        }
        let state = self._tools.entry(tool_id.clone()).or_default();
        if let Some(kind) = _non_empty(update.get("kind")) {
            state.kind = kind.to_owned();
        }
        if let Some(title) = _non_empty(update.get("title")) {
            state.title = Some(title.to_owned());
        }
        if let Some(name) = _non_empty(update.get("name")) {
            state.name = Some(name.to_owned());
        }
        let args = update.get("args").or_else(|| update.get("rawInput"));
        if let Some(extracted_detail) = args.and_then(|value| {
            [
                "command",
                "CommandLine",
                "file_path",
                "path",
                "query",
                "url"
            ]
            .iter()
            .find_map(|field| _non_empty(value.get(*field)))
        }) {
            state.detail = Some(extracted_detail.to_owned());
        }
        if let Some(status) = _parse_tool_status(update.get("status").and_then(Value::as_str)) {
            state.status = Some(status);
        }
        if let Some(output) = _extract_tool_output(update) {
            state.output = output;
        }

        let key = match state.kind.as_str() {
            "execute" => "conversation-activity-ran",
            "read" | "search" => "conversation-activity-explored",
            "edit" | "write" | "delete" => "conversation-activity-edited",
            "fetch" => "conversation-activity-opened",
            _ => "conversation-activity-used"
        };
        let detail = state
            .title
            .as_deref()
            .or(state.detail.as_deref())
            .or(state.name.as_deref())
            .unwrap_or(if state.kind.is_empty() {
                "tool"
            } else {
                state.kind.as_str()
            });

        let status = state.status.unwrap_or(if replaying {
            ProviderToolStatus::Completed
        } else {
            ProviderToolStatus::InProgress
        });

        let mut message =
            ProviderMessage::new(tool_id, ConversationMessageRole::Tool, state.output.clone());
        message.activity = true;
        message.status = Some(status);
        message.summary = Some(ProviderMessage::activity_summary(key, detail));
        message.turn_id = turn_id.map(str::to_owned);
        message.timestamp = timestamp;
        Some(message)
    }

    fn _segment_id(&mut self, kind: SegmentKind, native_id: Option<&str>) -> String {
        if let Some((id, current_kind, current_native)) = &self._active_segment
            && *current_kind == kind
            && current_native.as_deref() == native_id
        {
            return id.clone();
        }
        self._segment_seq += 1;
        let prefix = match kind {
            SegmentKind::Assistant => "assistant",
            SegmentKind::Thought => "thought",
            SegmentKind::User => "user"
        };
        let id = format!("acp-{prefix}-{}", self._segment_seq);
        self._active_segment = Some((id.clone(), kind, native_id.map(str::to_owned)));
        id
    }
}

pub(super) fn build_permission_event(
    request_id: Value,
    params: &Value,
    expected_session: &str,
    replies: &Sender<PermissionDecision>
) -> Result<SessionEvent, AcpRpcError> {
    if let Some(session_id) = params.get("sessionId").and_then(Value::as_str)
        && session_id != expected_session
    {
        return Err(AcpRpcError {
            code: -32602,
            message: "Permission request targets a different session.".into(),
            data: None
        });
    }
    let options_array = params
        .get("options")
        .and_then(Value::as_array)
        .filter(|opts| !opts.is_empty())
        .ok_or_else(|| AcpRpcError {
            code: -32602,
            message: "Permission request had no options.".into(),
            data: None
        })?;

    let mut options = Vec::new();
    let mut labels = Vec::new();
    let mut seen_option_ids = HashSet::new();
    for entry in options_array {
        if options.len() >= 16 {
            break;
        }
        let Some(option_id) = entry.get("optionId").and_then(Value::as_str) else {
            continue;
        };
        if option_id.is_empty()
            || option_id.len() > 128
            || option_id
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace())
            || !seen_option_ids.insert(option_id.to_owned())
        {
            continue;
        }
        let raw_name = entry
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(option_id);
        let cleaned_name: String = raw_name
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .take(126)
            .collect::<String>()
            .trim()
            .to_owned();
        if cleaned_name.is_empty() {
            continue;
        }
        let tone = match entry.get("kind").and_then(Value::as_str) {
            Some("allow_once" | "allow_always") => {
                nanika_protocol::ConversationPermissionOptionTone::Allow
            }
            Some("reject_once" | "reject_always") => {
                nanika_protocol::ConversationPermissionOptionTone::Deny
            }
            _ => nanika_protocol::ConversationPermissionOptionTone::Neutral
        };
        options.push(ProviderPermissionOption {
            id: option_id.into(),
            name: cleaned_name.clone(),
            tone
        });
        labels.push(LocalizedText::Literal(cleaned_name));
    }
    if options.is_empty() {
        return Err(AcpRpcError {
            code: -32602,
            message: "Permission request had no valid options.".into(),
            data: None
        });
    }

    let tool_call = params.get("toolCall").unwrap_or(&Value::Null);
    let kind = tool_call.get("kind").and_then(Value::as_str).unwrap_or("");
    let description_key = match kind {
        "execute" | "command" => "permission-command",
        "edit" | "write" => "permission-file",
        _ => "permission-tool"
    };
    let description = message(description_key, [("provider".into(), "Antigravity".into())]);

    let mut raw_sources = Vec::new();
    if let Some(args) = tool_call.get("args") {
        raw_sources.push(("args", args));
    }
    if let Some(raw_input) = tool_call.get("rawInput") {
        raw_sources.push(("rawInput", raw_input));
    }
    let summary_input = crate::adapter_support::build_permission_summary(
        _non_empty(tool_call.get("name")),
        _non_empty(tool_call.get("title")),
        &raw_sources,
        &[]
    );

    let native_id = permission_key(&request_id);
    let reply_id = request_id;
    let mut sender = replies.clone();
    let responder = PermissionResponder::new(move |result| {
        let decision = result.map_err(|error| error.to_string());
        sender
            .try_send(PermissionDecision {
                id: reply_id,
                decision
            })
            .map_err(|error| {
                std::io::Error::other(format!("Failed to queue permission decision: {error}"))
            })
    });

    Ok(SessionEvent::Permission {
        description,
        labels,
        native_id,
        request: Box::new(ProviderPermission {
            session_id: expected_session.into(),
            input: summary_input,
            options
        }),
        responder
    })
}

pub(super) fn permission_outcome(decision: &ProviderPermissionDecision) -> Value {
    match decision {
        ProviderPermissionDecision::Selected(option_id) => json!({
            "outcome": {
                "outcome": "selected",
                "optionId": option_id
            }
        }),
        ProviderPermissionDecision::Cancelled => json!({
            "outcome": {
                "outcome": "cancelled"
            }
        })
    }
}

pub(super) fn permission_key(id: &Value) -> String {
    match id {
        Value::String(id) => format!("str:{id}"),
        other => format!("acp-perm-{other}")
    }
}

fn _parse_tool_status(raw: Option<&str>) -> Option<ProviderToolStatus> {
    match raw? {
        "pending" => Some(ProviderToolStatus::Pending),
        "in_progress" => Some(ProviderToolStatus::InProgress),
        "completed" => Some(ProviderToolStatus::Completed),
        "failed" | "error" => Some(ProviderToolStatus::Failed),
        _ => None
    }
}

fn _chunk_message_id(update: &Value) -> Option<&str> {
    update
        .get("messageId")
        .or_else(|| update.pointer("/_meta/messageId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

fn _chunk_text(update: &Value) -> Option<String> {
    let content = update.get("content")?;
    if let Some(text) = content.get("text").and_then(Value::as_str) {
        return Some(text.to_owned());
    }
    if let Some(items) = content.as_array() {
        let joined = items
            .iter()
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("");
        return (!joined.is_empty()).then_some(joined);
    }
    None
}

fn _extract_tool_output(update: &Value) -> Option<String> {
    if let Some(content) = update.get("content").and_then(Value::as_array) {
        let mut parts = Vec::new();
        for item in content {
            match item.get("type").and_then(Value::as_str) {
                Some("diff") => {
                    let path = item.get("path").and_then(Value::as_str).unwrap_or("file");
                    let new_text = item.get("newText").and_then(Value::as_str).unwrap_or("");
                    if !new_text.is_empty() {
                        parts.push(format!("{path}:\n{new_text}"));
                    } else {
                        parts.push(path.to_owned());
                    }
                }
                _ => {
                    if let Some(text) = item
                        .pointer("/content/text")
                        .and_then(Value::as_str)
                        .or_else(|| item.get("text").and_then(Value::as_str))
                    {
                        parts.push(text.to_owned());
                    }
                }
            }
        }
        let joined = parts.join("\n");
        if !joined.trim().is_empty() {
            return Some(compact_excerpt(&joined, 1024));
        }
    }
    if let Some(raw_output) = update.get("rawOutput") {
        let raw = match raw_output {
            Value::String(text) => text.clone(),
            other if !other.is_null() => other.to_string(),
            _ => String::new()
        };
        if !raw.trim().is_empty() {
            return Some(compact_excerpt(&raw, 1024));
        }
    }
    None
}

fn _parse_commands(update: &Value) -> Option<Vec<String>> {
    let commands = update.get("availableCommands").and_then(Value::as_array)?;
    let mut parsed = Vec::new();
    let mut seen = HashSet::new();
    for entry in commands {
        if parsed.len() >= 512 {
            break;
        }
        let Some(raw_name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let has_hint = entry.get("input").is_some_and(|input| !input.is_null());
        if let Some((name, formatted)) = crate::adapter_support::sanitize_native_command(
            raw_name,
            &["new", "resume", "permissions"],
            has_hint
        ) && seen.insert(name)
        {
            parsed.push(formatted);
        }
    }
    Some(parsed)
}

pub(super) fn publish_configuration(
    session_id: &str,
    draft: bool,
    config: &AcpConfigState,
    events: &impl Fn(SessionEvent) -> std::io::Result<()>
) -> std::io::Result<()> {
    if draft {
        _publish(
            events,
            SessionEvent::DraftConfigured {
                config: config.controls(),
                modes: config.modes.clone(),
                metadata: acp::policy_metadata(config.modes.as_ref())
            }
        )
    } else {
        _publish(
            events,
            SessionEvent::Configured {
                session: session_id.into(),
                config: config.controls(),
                modes: config.modes.clone(),
                metadata: acp::policy_metadata(config.modes.as_ref()),
                pending: false
            }
        )
    }
}

fn _non_empty(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn _publish(
    events: &impl Fn(SessionEvent) -> std::io::Result<()>,
    event: SessionEvent
) -> std::io::Result<()> {
    crate::adapter_support::publish_event(events, event)
}
