use crate::{ProviderMessage, ProviderToolStatus, compact_excerpt};
use nanika_protocol::{ConversationMessageRole, LocalizedText};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::Hasher
};

const MAX_TRACKED_KEYS: usize = 16_384;

type _FingerprintKey = (String, &'static str, u64);

struct _StreamedBuffer {
    kind: &'static str,
    block_id: String,
    hasher: DefaultHasher,
    len: usize,
    has_timestamp: bool
}

struct _CommittedBlock {
    block_id: String,
    has_timestamp: bool
}

enum _BlockAction {
    Emit,
    Backfill(String),
    Skip
}

#[derive(Default)]
pub(super) struct TurnContentState {
    _current_msg_id: Option<String>,
    _fallback_index: usize,
    _next_seq: usize,
    _streamed_buffers: HashMap<usize, _StreamedBuffer>,
    _emitted_fingerprints: HashMap<_FingerprintKey, usize>,
    _emitted_streamed: HashMap<_FingerprintKey, Vec<_CommittedBlock>>,
    _emitted_assistant_tools: HashSet<String>,
    _finalized_tools: HashSet<String>
}

impl TurnContentState {
    pub(super) fn process_stream_event(
        &mut self,
        event: &Value,
        turn_id: Option<&str>,
        timestamp: Option<i64>
    ) -> Option<(ProviderMessage, bool)> {
        let kind = event.get("type").and_then(Value::as_str)?;
        match kind {
            "message_start" => {
                self._commit_all_streamed();
                if let Some(id) = event
                    .pointer("/message/id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                {
                    self._current_msg_id = Some(id.into());
                } else {
                    self._fallback_index += 1;
                    self._current_msg_id = Some(format!("claude-msg-{}", self._fallback_index));
                }
                None
            }
            "content_block_start" => {
                let block = event.get("content_block")?;
                if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                    return None;
                }
                let raw_tool_id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty())?;
                let tool_id = format!("claude-tool-{raw_tool_id}");
                let tool_name = block.get("name").and_then(Value::as_str).unwrap_or("Tool");
                let input = block.get("input").unwrap_or(&Value::Null);
                Some((
                    _tool_message(
                        &tool_id,
                        tool_name,
                        input,
                        ProviderToolStatus::InProgress,
                        String::new(),
                        turn_id,
                        timestamp
                    ),
                    false
                ))
            }
            "content_block_delta" => {
                let index = event
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|index| usize::try_from(index).ok())?;
                let delta = event.get("delta")?;
                if self._current_msg_id.is_none() {
                    self._fallback_index += 1;
                    self._current_msg_id = Some(format!("claude-msg-{}", self._fallback_index));
                }
                let msg_id = self._current_msg_id.as_deref().unwrap();
                let (kind_key, role, activity, payload) =
                    match delta.get("type").and_then(Value::as_str) {
                        Some("text_delta") => {
                            let text = delta
                                .get("text")
                                .and_then(Value::as_str)
                                .filter(|text| !text.is_empty())?;
                            ("text", ConversationMessageRole::Assistant, false, text)
                        }
                        Some("thinking_delta") => {
                            let thinking = delta
                                .get("thinking")
                                .and_then(Value::as_str)
                                .filter(|thinking| !thinking.is_empty())?;
                            ("thinking", ConversationMessageRole::Tool, true, thinking)
                        }
                        _ => return None
                    };
                let entry =
                    self._streamed_buffers
                        .entry(index)
                        .or_insert_with(|| _StreamedBuffer {
                            kind: kind_key,
                            block_id: format!("{msg_id}:s:{index}"),
                            hasher: DefaultHasher::new(),
                            len: 0,
                            has_timestamp: false
                        });
                entry.hasher.write(payload.as_bytes());
                entry.len += payload.len();
                entry.has_timestamp |= timestamp.is_some();
                let mut message =
                    ProviderMessage::new(entry.block_id.clone(), role, payload.into());
                message.activity = activity;
                message.turn_id = turn_id.map(str::to_owned);
                message.timestamp = timestamp;
                Some((message, true))
            }
            "content_block_stop" => {
                if let Some(index) = event
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|index| usize::try_from(index).ok())
                    && let Some(msg_id) = self._current_msg_id.clone()
                {
                    self._commit_streamed_key(&msg_id, index);
                }
                None
            }
            "message_stop" => {
                self._commit_all_streamed();
                None
            }
            _ => None
        }
    }

    fn _commit_all_streamed(&mut self) {
        if self._streamed_buffers.is_empty() {
            return;
        }
        let Some(msg_id) = self._current_msg_id.clone() else {
            self._streamed_buffers.clear();
            return;
        };
        let keys: Vec<_> = self._streamed_buffers.keys().copied().collect();
        for index in keys {
            self._commit_streamed_key(&msg_id, index);
        }
    }

    fn _commit_streamed_key(&mut self, msg_id: &str, index: usize) {
        if let Some(buffer) = self._streamed_buffers.remove(&index)
            && buffer.len > 0
            && self._emitted_fingerprints.len() < MAX_TRACKED_KEYS
        {
            let fingerprint_key = (msg_id.to_owned(), buffer.kind, buffer.hasher.finish());
            let count = self
                ._emitted_fingerprints
                .entry(fingerprint_key.clone())
                .or_insert(0);
            *count += 1;
            if self._emitted_streamed.len() < MAX_TRACKED_KEYS {
                self._emitted_streamed
                    .entry(fingerprint_key)
                    .or_default()
                    .push(_CommittedBlock {
                        block_id: buffer.block_id,
                        has_timestamp: buffer.has_timestamp
                    });
            }
        }
    }

    fn _commit_matching_streamed_buffer(&mut self, msg_id: &str, kind: &'static str, text: &str) {
        if self._current_msg_id.as_deref() != Some(msg_id) {
            return;
        }
        let hash = _fingerprint(text);
        let matched = self
            ._streamed_buffers
            .iter()
            .filter(|(_, buffer)| {
                buffer.kind == kind && buffer.len == text.len() && buffer.hasher.finish() == hash
            })
            .map(|(index, _)| *index)
            .min();
        if let Some(index) = matched {
            self._commit_streamed_key(msg_id, index);
        }
    }

    fn _classify_assistant_block(
        &mut self,
        msg_id: &str,
        kind: &'static str,
        text: &str,
        timestamp: Option<i64>,
        frame_seen: &mut HashMap<(&'static str, u64), usize>
    ) -> _BlockAction {
        let hash = _fingerprint(text);
        let current = frame_seen.entry((kind, hash)).or_insert(0);
        *current += 1;
        let seen_before = self
            ._emitted_fingerprints
            .get(&(msg_id.to_owned(), kind, hash))
            .copied()
            .unwrap_or(0);
        if *current > seen_before {
            self._commit_matching_streamed_buffer(msg_id, kind, text);
        }
        let fingerprint_key = (msg_id.to_owned(), kind, hash);
        if !self._emitted_fingerprints.contains_key(&fingerprint_key)
            && self._emitted_fingerprints.len() >= MAX_TRACKED_KEYS
        {
            self._emitted_fingerprints.clear();
            self._emitted_streamed.clear();
        }
        let total_seen = self
            ._emitted_fingerprints
            .entry(fingerprint_key.clone())
            .or_insert(0);
        if *current <= *total_seen {
            if timestamp.is_some()
                && let Some(entries) = self._emitted_streamed.get_mut(&fingerprint_key)
                && let Some(committed) = entries.get_mut(*current - 1)
                && !committed.has_timestamp
            {
                committed.has_timestamp = true;
                return _BlockAction::Backfill(committed.block_id.clone());
            }
            return _BlockAction::Skip;
        }
        *total_seen = *current;
        _BlockAction::Emit
    }

    pub(super) fn process_assistant(
        &mut self,
        frame: &Value,
        turn_id: Option<&str>
    ) -> Vec<(ProviderMessage, bool)> {
        let fallback = frame
            .pointer("/message/id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                self._fallback_index += 1;
                format!("claude-msg-{}", self._fallback_index)
            });
        self._decode_assistant(frame, &fallback, None, turn_id)
    }

    pub(super) fn process_assistant_replay(
        &mut self,
        frame: &Value,
        unique_prefix: &str
    ) -> Vec<(ProviderMessage, bool)> {
        let dedup_key = frame
            .pointer("/message/id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .unwrap_or(unique_prefix)
            .to_owned();
        self._decode_assistant(frame, &dedup_key, Some(unique_prefix), None)
    }

    pub(super) fn process_user(
        &mut self,
        frame: &Value,
        fallback_id: &str,
        turn_id: Option<&str>,
        include_user_text: bool
    ) -> Vec<(ProviderMessage, bool)> {
        let messages = process_user_frame(frame, fallback_id, turn_id, include_user_text);
        for (message, _) in &messages {
            if message.activity && message.status.is_some() {
                if !self._finalized_tools.contains(&message.id)
                    && self._finalized_tools.len() >= MAX_TRACKED_KEYS
                {
                    self._finalized_tools.clear();
                }
                self._finalized_tools.insert(message.id.clone());
            }
        }
        messages
    }

    fn _decode_assistant(
        &mut self,
        frame: &Value,
        msg_id: &str,
        replay_prefix: Option<&str>,
        turn_id: Option<&str>
    ) -> Vec<(ProviderMessage, bool)> {
        let Some(blocks) = frame.pointer("/message/content").and_then(Value::as_array) else {
            return Vec::new();
        };
        let timestamp = crate::adapter_support::parse_timestamp(frame);
        let mut frame_seen: HashMap<(&'static str, u64), usize> = HashMap::new();
        let mut output = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(text) = block.get("text").and_then(Value::as_str)
                        && !text.is_empty()
                    {
                        match self._classify_assistant_block(
                            msg_id,
                            "text",
                            text,
                            timestamp,
                            &mut frame_seen
                        ) {
                            _BlockAction::Emit => {
                                let block_id = if let Some(prefix) = replay_prefix {
                                    format!("{prefix}:block:{index}")
                                } else {
                                    self._next_seq += 1;
                                    format!("{msg_id}:f:{}", self._next_seq)
                                };
                                let mut message = ProviderMessage::new(
                                    block_id,
                                    ConversationMessageRole::Assistant,
                                    text.into()
                                );
                                message.turn_id = turn_id.map(str::to_owned);
                                message.timestamp = timestamp;
                                output.push((message, false));
                            }
                            _BlockAction::Backfill(block_id) => {
                                let mut message = ProviderMessage::new(
                                    block_id,
                                    ConversationMessageRole::Assistant,
                                    String::new()
                                );
                                message.turn_id = turn_id.map(str::to_owned);
                                message.timestamp = timestamp;
                                output.push((message, true));
                            }
                            _BlockAction::Skip => {}
                        }
                    }
                }
                Some("thinking") => {
                    if let Some(thinking) = block.get("thinking").and_then(Value::as_str)
                        && !thinking.is_empty()
                    {
                        match self._classify_assistant_block(
                            msg_id,
                            "thinking",
                            thinking,
                            timestamp,
                            &mut frame_seen
                        ) {
                            _BlockAction::Emit => {
                                let block_id = if let Some(prefix) = replay_prefix {
                                    format!("{prefix}:block:{index}")
                                } else {
                                    self._next_seq += 1;
                                    format!("{msg_id}:f:{}", self._next_seq)
                                };
                                let mut message = ProviderMessage::new(
                                    block_id,
                                    ConversationMessageRole::Tool,
                                    thinking.into()
                                );
                                message.activity = true;
                                message.turn_id = turn_id.map(str::to_owned);
                                message.timestamp = timestamp;
                                output.push((message, false));
                            }
                            _BlockAction::Backfill(block_id) => {
                                let mut message = ProviderMessage::new(
                                    block_id,
                                    ConversationMessageRole::Tool,
                                    String::new()
                                );
                                message.activity = true;
                                message.turn_id = turn_id.map(str::to_owned);
                                message.timestamp = timestamp;
                                output.push((message, true));
                            }
                            _BlockAction::Skip => {}
                        }
                    }
                }
                Some("tool_use") => {
                    let raw_tool_id = block
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|id| !id.is_empty());
                    let tool_id = match raw_tool_id {
                        Some(id) => format!("claude-tool-{id}"),
                        None => format!("{msg_id}:t:{index}")
                    };
                    if self._finalized_tools.contains(&tool_id)
                        || self._emitted_assistant_tools.contains(&tool_id)
                    {
                        continue;
                    }
                    if self._emitted_assistant_tools.len() >= MAX_TRACKED_KEYS {
                        self._emitted_assistant_tools.clear();
                    }
                    self._emitted_assistant_tools.insert(tool_id.clone());
                    let tool_name = block.get("name").and_then(Value::as_str).unwrap_or("Tool");
                    let input = block.get("input").unwrap_or(&Value::Null);
                    let status = if replay_prefix.is_some() {
                        ProviderToolStatus::Completed
                    } else {
                        ProviderToolStatus::InProgress
                    };
                    output.push((
                        _tool_message(
                            &tool_id,
                            tool_name,
                            input,
                            status,
                            String::new(),
                            turn_id,
                            timestamp
                        ),
                        false
                    ));
                }
                _ => {}
            }
        }
        output
    }
}

pub(super) fn process_user_frame(
    frame: &Value,
    fallback_id: &str,
    turn_id: Option<&str>,
    include_user_text: bool
) -> Vec<(ProviderMessage, bool)> {
    let Some(content) = frame.pointer("/message/content") else {
        return Vec::new();
    };
    let timestamp = crate::adapter_support::parse_timestamp(frame);
    match content {
        Value::String(text) if include_user_text => {
            _user_text_message(fallback_id, text, timestamp)
                .into_iter()
                .map(|msg| (msg, false))
                .collect()
        }
        Value::Array(blocks) => {
            let mut output = Vec::new();
            let mut user_texts = Vec::new();
            for block in blocks {
                match block.get("type").and_then(Value::as_str) {
                    Some("tool_result") => {
                        let Some(raw_tool_id) = block
                            .get("tool_use_id")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|id| !id.is_empty())
                        else {
                            continue;
                        };
                        let is_error = block.get("is_error").and_then(Value::as_bool) == Some(true);
                        let status = if is_error {
                            ProviderToolStatus::Failed
                        } else {
                            ProviderToolStatus::Completed
                        };
                        let text = _extract_tool_result_text(block.get("content"));
                        let mut message = ProviderMessage::new(
                            format!("claude-tool-{raw_tool_id}"),
                            ConversationMessageRole::Tool,
                            text
                        );
                        message.activity = true;
                        message.status = Some(status);
                        message.turn_id = turn_id.map(str::to_owned);
                        message.timestamp = timestamp;
                        output.push((message, false));
                    }
                    Some("text") if include_user_text => {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            user_texts.push(text);
                        }
                    }
                    _ => {}
                }
            }
            if include_user_text && !user_texts.is_empty() {
                let joined = user_texts.join("\n");
                if let Some(message) = _user_text_message(fallback_id, &joined, timestamp) {
                    output.push((message, false));
                }
            }
            output
        }
        _ => Vec::new()
    }
}

fn _tool_summary(name: &str, input: &Value) -> LocalizedText {
    let detail = match name {
        "Bash" => _pick_str(input, &["description", "command"]).unwrap_or("shell"),
        "Read" | "Glob" | "Grep" | "LS" => {
            _pick_str(input, &["file_path", "path", "pattern"]).unwrap_or("workspace")
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            _pick_str(input, &["file_path", "notebook_path", "path"]).unwrap_or("file")
        }
        "WebSearch" => _pick_str(input, &["query"]).unwrap_or("web"),
        "WebFetch" => _pick_str(input, &["url"]).unwrap_or("page"),
        _ => _pick_str(
            input,
            &["description", "command", "file_path", "path", "query"]
        )
        .unwrap_or(name)
    };
    let key = match name {
        "Bash" => "conversation-activity-ran",
        "Read" | "Glob" | "Grep" | "LS" => "conversation-activity-explored",
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "conversation-activity-edited",
        "WebSearch" => "conversation-activity-searched",
        "WebFetch" => "conversation-activity-opened",
        _ => "conversation-activity-used"
    };
    ProviderMessage::activity_summary(key, detail)
}

fn _tool_message(
    id: &str,
    name: &str,
    input: &Value,
    status: ProviderToolStatus,
    text: String,
    turn_id: Option<&str>,
    timestamp: Option<i64>
) -> ProviderMessage {
    let mut message = ProviderMessage::new(id.into(), ConversationMessageRole::Tool, text);
    message.activity = true;
    message.status = Some(status);
    message.summary = Some(_tool_summary(name, input));
    message.turn_id = turn_id.map(str::to_owned);
    message.timestamp = timestamp;
    message
}

fn _user_text_message(id: &str, text: &str, timestamp: Option<i64>) -> Option<ProviderMessage> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("<local-command-")
        || trimmed.starts_with("<command-name>")
    {
        return None;
    }
    let mut message =
        ProviderMessage::new(id.into(), ConversationMessageRole::User, text.to_owned());
    message.timestamp = timestamp;
    Some(message)
}

fn _extract_tool_result_text(content: Option<&Value>) -> String {
    let raw = match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                if item.get("type").and_then(Value::as_str) == Some("text") {
                    item.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new()
    };
    if raw.trim().is_empty() {
        return String::new();
    }
    compact_excerpt(&raw, 1024)
}

fn _pick_str<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn _fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(text.as_bytes());
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::TurnContentState;
    use serde_json::json;

    #[test]
    fn empty_message_start_id_falls_back_to_generated_id() {
        let mut state = TurnContentState::default();
        assert!(
            state
                .process_stream_event(
                    &json!({"type": "message_start", "message": {"id": "   "}}),
                    Some("turn-1"),
                    None
                )
                .is_none()
        );
        let delta = state
            .process_stream_event(
                &json!({
                    "type": "content_block_delta",
                    "index": 0,
                    "delta": {"type": "text_delta", "text": "hello"}
                }),
                Some("turn-1"),
                None
            )
            .expect("delta message");
        assert_eq!(delta.0.id, "claude-msg-1:s:0");
        assert_eq!(delta.0.text, "hello");
    }

    #[test]
    fn cumulative_assistant_frames_do_not_revert_finalized_tools_or_duplicate_missing_ids() {
        let mut state = TurnContentState::default();
        let started = state
            .process_stream_event(
                &json!({
                    "type": "content_block_start",
                    "index": 0,
                    "content_block": {"type": "tool_use", "id": "t-1", "name": "Bash"}
                }),
                Some("turn-1"),
                None
            )
            .expect("stream start tool");
        assert_eq!(
            started.0.status,
            Some(super::ProviderToolStatus::InProgress)
        );

        let first_assistant = state.process_assistant(
            &json!({
                "message": {
                    "id": "msg-a",
                    "content": [
                        {"type": "tool_use", "id": "t-1", "name": "Bash", "input": {"command": "pwd"}},
                        {"type": "tool_use", "name": "Read", "input": {"file_path": "/tmp/x"}}
                    ]
                }
            }),
            Some("turn-1")
        );
        assert_eq!(first_assistant.len(), 2);
        assert_eq!(first_assistant[0].0.id, "claude-tool-t-1");
        assert_eq!(first_assistant[1].0.id, "msg-a:t:1");

        let user_msgs = state.process_user(
            &json!({
                "message": {
                    "content": [{"type": "tool_result", "tool_use_id": "t-1", "content": "/workspace"}]
                }
            }),
            "u-1",
            Some("turn-1"),
            false
        );
        assert_eq!(user_msgs.len(), 1);
        assert_eq!(
            user_msgs[0].0.status,
            Some(super::ProviderToolStatus::Completed)
        );
        assert_eq!(user_msgs[0].0.text, "/workspace");

        let second_assistant = state.process_assistant(
            &json!({
                "message": {
                    "id": "msg-a",
                    "content": [
                        {"type": "tool_use", "id": "t-1", "name": "Bash", "input": {"command": "pwd"}},
                        {"type": "tool_use", "name": "Read", "input": {"file_path": "/tmp/x"}}
                    ]
                }
            }),
            Some("turn-1")
        );
        assert!(second_assistant.is_empty());
    }
}
