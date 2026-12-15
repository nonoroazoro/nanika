use crate::{ProviderPrompt, session::AgentProcess, session::SessionEvent};
use base64::{Engine, engine::general_purpose::STANDARD};
use nanika_platform::ResolvedExecutable;
use nanika_protocol::{ConversationPromptPart, ViewMetadata, ViewMetadataValue, message};
use serde_json::{Map, Value};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    process::Command
};

const MAX_PROMPT_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TOTAL_PROMPT_IMAGE_BYTES: u64 = 11 * 1024 * 1024;

/// Maps a reasoning effort identifier to a consistent human-readable fallback display name.
pub(crate) fn effort_display_name(effort: &str) -> &str {
    match effort {
        "none" => "None",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "XHigh",
        "max" => "Max",
        "ultra" => "Ultra",
        other => other
    }
}

/// Formats an attachment reference into the `@path` or filename representation used by CLIs.
pub fn file_reference(path: &str, name: &str) -> String {
    if !path.is_empty() {
        format!("@{path}")
    } else {
        name.to_owned()
    }
}

/// Renders a prompt into plain display text, converting file attachments via [`file_reference`].
pub fn prompt_display_text(prompt: &ProviderPrompt) -> String {
    prompt
        .parts
        .iter()
        .map(|part| match part {
            ConversationPromptPart::Text { text } => text.clone(),
            ConversationPromptPart::File { path, name, .. } => file_reference(path, name)
        })
        .collect()
}

/// Validates and base64-encodes a local image attachment while guarding against symlink/TOCTOU swaps.
pub fn encode_image(
    path: &Path,
    used_bytes: u64,
    max_image_bytes: u64,
    max_total_bytes: u64
) -> Option<(&'static str, String, u64)> {
    if !path.is_absolute() || used_bytes >= max_total_bytes {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    let budget = max_image_bytes.min(max_total_bytes - used_bytes);
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > budget {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let opened_meta = file.metadata().ok()?;
    if !opened_meta.file_type().is_file() || opened_meta.len() > budget {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.dev() != opened_meta.dev() || meta.ino() != opened_meta.ino() {
            return None;
        }
    }
    let mut bytes = Vec::with_capacity(usize::try_from(opened_meta.len()).ok()?);
    file.by_ref()
        .take(budget + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let byte_len = u64::try_from(bytes.len()).ok()?;
    if byte_len == 0 || byte_len > budget {
        return None;
    }
    let format = image::guess_format(&bytes).ok()?;
    let media_type = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::WebP => "image/webp",
        _ => return None
    };
    Some((media_type, STANDARD.encode(&bytes), byte_len))
}

const MAX_PERMISSION_DESCRIPTION_CHARS: usize = 2_048;

/// Produces a bounded, control-safe summary of a tool/permission input payload for UI display.
pub fn bounded_permission_input(input: &Value) -> Value {
    let presets = [
        (1_800usize, 16usize, 8usize, 4usize),
        (1_024, 12, 6, 4),
        (512, 8, 4, 3),
        (256, 6, 3, 3),
        (128, 4, 2, 2),
        (64, 4, 2, 2)
    ];
    for (max_str, max_map, max_array, max_depth) in presets {
        let candidate = _bound_value(input, 0, max_str, max_map, max_array, max_depth);
        if describe_permission_input(&candidate).chars().count() <= MAX_PERMISSION_DESCRIPTION_CHARS
        {
            return candidate;
        }
    }

    let fallback_raw = serde_json::to_string(&_bound_value(input, 0, 512, 8, 4, 3))
        .unwrap_or_else(|_| String::from("…"));
    for budget in [1_800usize, 1_400, 1_000, 600, 300, 100] {
        let summary = _bound_text(&fallback_raw, budget);
        let candidate = serde_json::json!({ "summary": summary });
        if describe_permission_input(&candidate).chars().count() <= MAX_PERMISSION_DESCRIPTION_CHARS
        {
            return candidate;
        }
    }
    serde_json::json!({ "summary": "…" })
}

/// Renders a permission input payload consistently for both UI display and budget checks.
pub fn describe_permission_input(input: &Value) -> String {
    if let Some(fields) = input.as_object()
        && !fields.is_empty()
        && fields.iter().all(|(key, value)| {
            matches!(
                key.as_str(),
                "command"
                    | "CommandLine"
                    | "cwd"
                    | "file_path"
                    | "path"
                    | "description"
                    | "pattern"
                    | "query"
                    | "tool"
                    | "url"
            ) && value.is_string()
        })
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

fn _bound_value(
    value: &Value,
    depth: usize,
    max_str: usize,
    max_map: usize,
    max_array: usize,
    max_depth: usize
) -> Value {
    match value {
        Value::String(text) => Value::String(_bound_text(text, max_str)),
        Value::Array(items) => {
            if depth >= max_depth {
                return Value::String(format!("[{} items]", items.len()));
            }
            let bounded: Vec<_> = items
                .iter()
                .take(max_array)
                .map(|item| _bound_value(item, depth + 1, max_str, max_map, max_array, max_depth))
                .collect();
            Value::Array(bounded)
        }
        Value::Object(map) => {
            if depth >= max_depth {
                return Value::String(format!("{{{} fields}}", map.len()));
            }
            let mut bounded = serde_json::Map::new();
            for (key, val) in map.iter().take(max_map) {
                bounded.insert(
                    _bound_text(key, 128),
                    _bound_value(val, depth + 1, max_str, max_map, max_array, max_depth)
                );
            }
            Value::Object(bounded)
        }
        other => other.clone()
    }
}

fn _bound_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut bounded = String::with_capacity(max_chars.min(text.len()));
    let mut chars = text.chars().map(|ch| {
        if ch.is_control() && !matches!(ch, '\n' | '\t') {
            ' '
        } else {
            ch
        }
    });
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return bounded;
        };
        bounded.push(ch);
    }
    if chars.next().is_some() {
        bounded.pop();
        bounded.push('…');
    }
    bounded
}

fn _parse_rfc3339_seconds(input: &str) -> Option<i64> {
    let bytes = input.trim().as_bytes();
    // Minimum length: YYYY-MM-DDTHH:MM:SSZ (20 bytes)
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year = _parse_digits(&bytes[0..4])?;
    let month = _parse_digits(&bytes[5..7])? as u32;
    let day = _parse_digits(&bytes[8..10])? as u32;
    let hour = _parse_digits(&bytes[11..13])?;
    let minute = _parse_digits(&bytes[14..16])?;
    let second = _parse_digits(&bytes[17..19])?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day < 1
        || day > _days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    let mut pos = 19;
    if bytes.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        let frac_len = pos - frac_start;
        if frac_len == 0 || frac_len > 9 {
            return None;
        }
    }

    let tz = &bytes[pos..];
    let offset_secs: i64 = match tz {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] | [sign @ (b'+' | b'-'), h1, h2, m1, m2] => {
            let off_h = _parse_digits(&[*h1, *h2])?;
            let off_m = _parse_digits(&[*m1, *m2])?;
            if off_h > 23 || off_m > 59 {
                return None;
            }
            let mag = off_h * 3600 + off_m * 60;
            if *sign == b'-' { -mag } else { mag }
        }
        _ => return None
    };

    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m_adj = i64::from(month) + if month > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let unix_days = era * 146_097 + doe - 719_468;
    let unix_secs = unix_days * 86_400 + hour * 3600 + minute * 60 + second.min(59) - offset_secs;
    (0..=253_402_300_799)
        .contains(&unix_secs)
        .then_some(unix_secs)
}

fn _parse_digits(slice: &[u8]) -> Option<i64> {
    if slice.is_empty() || !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(slice).ok()?.parse().ok()
}

fn _days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 0
    }
}

/// Applies proxy settings, spawns `command`, passes stdio to `run`, and ensures process cleanup
/// preserves the primary failure.
pub(crate) async fn run_stdio_process<F>(
    mut command: Command,
    proxy: Option<&str>,
    run: impl FnOnce(async_process::ChildStdin, async_process::ChildStdout) -> F
) -> io::Result<()>
where
    F: std::future::Future<Output = io::Result<()>>
{
    AgentProcess::apply_proxy(&mut command, proxy);
    let mut process = AgentProcess::spawn(command)?;
    let (stdin, stdout) = process.take_stdio()?;
    let result = run(stdin, stdout).await;
    close_with_primary_error(&mut process, result)
}

/// Runs a stdio-backed provider task until completion or `shutdown`, then closes the process.
pub(crate) async fn run_stdio_until_shutdown<F>(
    command: Command,
    proxy: Option<&str>,
    shutdown: futures_channel::oneshot::Receiver<()>,
    run: impl FnOnce(async_process::ChildStdin, async_process::ChildStdout) -> F
) -> io::Result<()>
where
    F: std::future::Future<Output = io::Result<()>>
{
    run_stdio_process(command, proxy, |stdin, stdout| async move {
        let mut shutdown = shutdown;
        futures_lite::future::race(run(stdin, stdout), async {
            let _ = (&mut shutdown).await;
            Ok(())
        })
        .await
    })
    .await
}

/// Closes `process`, enriches stream/task errors with stderr, and preserves the primary failure.
pub fn close_with_primary_error(
    process: &mut AgentProcess,
    result: io::Result<()>
) -> io::Result<()> {
    let close_result = process.close();
    let primary = process.attach_stderr_on_error(result);
    match (primary, close_result) {
        (Err(error), _) => Err(error),
        (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(())
    }
}

/// Parses an optional native Unix timestamp (seconds, milliseconds, or RFC 3339) into Unix seconds.
pub fn parse_timestamp(value: &Value) -> Option<i64> {
    let raw = value
        .get("timestamp")
        .filter(|entry| !entry.is_null())
        .or_else(|| value.pointer("/_meta/timestamp"))?;
    match raw {
        Value::Number(num) => {
            let integer = num.as_i64()?;
            if (0..=253_402_300_799).contains(&integer) {
                Some(integer)
            } else if (1_000_000_000_000..=253_402_300_799_999).contains(&integer) {
                Some(integer / 1000)
            } else {
                None
            }
        }
        Value::String(text) => _parse_rfc3339_seconds(text),
        _ => None
    }
}

/// Case-insensitive substring matcher over history entry fields for a pre-lowercased `needle`.
pub fn matches_history_query(needle: &str, fields: &[Option<&str>]) -> bool {
    needle.is_empty()
        || fields
            .iter()
            .flatten()
            .any(|field| field.to_ascii_lowercase().contains(needle))
}

pub(crate) enum EncodedPromptPart {
    Text(String),
    Image {
        media_type: &'static str,
        data: String
    }
}

/// Builds a provider command pre-configured with validated workspace directory, `PATH`, and `NO_COLOR`.
pub(crate) fn base_launch_command(
    executable: &ResolvedExecutable,
    directory: &Path
) -> io::Result<Command> {
    if !directory.is_absolute() || !directory.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "conversation directory must be an existing absolute directory"
        ));
    }
    let mut command = Command::new(&executable.candidate.launch_path);
    command
        .current_dir(directory)
        .env("PATH", &executable.search_path)
        .env("NO_COLOR", "1");
    Ok(command)
}

/// Encodes prompt text and file/image parts using shared per-image and total byte budgets.
pub(crate) fn encode_prompt_parts(
    prompt: &ProviderPrompt,
    allow_image: bool
) -> Vec<EncodedPromptPart> {
    let mut parts = Vec::new();
    let mut total_image_bytes = 0u64;
    for part in &prompt.parts {
        match part {
            ConversationPromptPart::Text { text } => {
                if !text.is_empty() {
                    parts.push(EncodedPromptPart::Text(text.clone()));
                }
            }
            ConversationPromptPart::File {
                path,
                name,
                image: true,
                ..
            } if allow_image => {
                if let Some((media_type, data, raw_len)) = encode_image(
                    Path::new(path),
                    total_image_bytes,
                    MAX_PROMPT_IMAGE_BYTES,
                    MAX_TOTAL_PROMPT_IMAGE_BYTES
                ) {
                    total_image_bytes += raw_len;
                    parts.push(EncodedPromptPart::Image { media_type, data });
                } else {
                    parts.push(EncodedPromptPart::Text(file_reference(path, name)));
                }
            }
            ConversationPromptPart::File { path, name, .. } => {
                parts.push(EncodedPromptPart::Text(file_reference(path, name)));
            }
        }
    }
    parts
}

/// Sanitizes an upstream native slash-command name, returning `(canonical_name, formatted_command)`.
pub(crate) fn sanitize_native_command(
    raw_name: &str,
    reserved: &[&str],
    has_hint: bool
) -> Option<(String, String)> {
    let name = raw_name.trim().trim_start_matches('/');
    if name.is_empty()
        || reserved.contains(&name)
        || name.len() > 120
        || name.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    let formatted = if has_hint {
        format!("/{name} ")
    } else {
        format!("/{name}")
    };
    Some((name.to_owned(), formatted))
}

/// Builds a bounded permission summary without allowing untrusted input keys to shadow host metadata.
pub(crate) fn build_permission_summary(
    tool_name: Option<&str>,
    description: Option<&str>,
    raw_sources: &[(&str, &Value)],
    extra_fields: &[(&str, Value)]
) -> Value {
    let mut summary = Map::new();
    for &(source_key, source) in raw_sources {
        match source {
            Value::Object(map) => {
                for (key, value) in map {
                    summary.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
            other if !other.is_null() => {
                summary
                    .entry(source_key.to_owned())
                    .or_insert_with(|| other.clone());
            }
            _ => {}
        }
    }
    if let Some(tool) = tool_name {
        summary.insert("tool".to_owned(), Value::String(tool.to_owned()));
    }
    if let Some(desc) = description {
        summary.insert("description".to_owned(), Value::String(desc.to_owned()));
    }
    for (key, value) in extra_fields {
        summary.insert((*key).to_owned(), value.clone());
    }
    bounded_permission_input(&Value::Object(summary))
}

pub(crate) fn approval_policy_metadata(label: &str) -> Vec<ViewMetadata> {
    vec![ViewMetadata {
        copyable: None,
        tone: None,
        title: message("context-approval", []),
        value: ViewMetadataValue::Text(label.into())
    }]
}

pub(crate) fn publish_event(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    event: SessionEvent
) -> io::Result<()> {
    events(event).map_err(io::Error::other)
}

pub(crate) fn reject_rename(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    submission: u32,
    title: String,
    reason: &'static str
) -> io::Result<()> {
    publish_event(
        events,
        SessionEvent::Renamed {
            submission,
            title,
            result: Err(io::Error::new(io::ErrorKind::Unsupported, reason))
        }
    )
}

pub(crate) fn clear_permissions<T>(
    events: &impl Fn(SessionEvent) -> io::Result<()>,
    pending: &mut Vec<T>,
    mut native_id: impl FnMut(T) -> String
) -> io::Result<()> {
    for entry in pending.drain(..) {
        publish_event(
            events,
            SessionEvent::PermissionResolved {
                native_id: native_id(entry)
            }
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bounded_permission_input_respects_total_rendered_budget() {
        let large_map: serde_json::Map<String, Value> = (0..16)
            .map(|i| (format!("field_{i}"), json!("v".repeat(400))))
            .collect();
        let payloads = [
            json!({"command": "a".repeat(3_000)}),
            json!({"command": "a".repeat(2 * 1024 * 1024)}),
            json!({"tool": "Write", "file_path": "/tmp/out.txt", "content": "\"line\"\n".repeat(700)}),
            Value::Object(large_map),
            json!({"a": {"b": {"c": {"d": {"e": "deep"}}}}})
        ];
        for raw in payloads {
            let bounded = bounded_permission_input(&raw);
            assert!(
                describe_permission_input(&bounded).chars().count()
                    <= MAX_PERMISSION_DESCRIPTION_CHARS
            );
        }
    }

    #[test]
    fn parse_timestamp_handles_rfc3339_offsets_meta_unix_units_and_invalid_inputs() {
        assert_eq!(
            parse_timestamp(&json!({"timestamp": "1970-01-01T00:00:00Z"})),
            Some(0)
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": "2026-11-16T15:02:19.877Z"})),
            Some(1_794_841_339)
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": "2024-02-29T14:34:56+02:00"})),
            parse_timestamp(&json!({"timestamp": "2024-02-29T12:34:56Z"}))
        );
        assert_eq!(
            parse_timestamp(&json!({"_meta": {"timestamp": "2026-11-16T15:02:11Z"}})),
            Some(1_794_841_331)
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": 1_700_000_000})),
            Some(1_700_000_000)
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": 1_700_000_000_500i64})),
            Some(1_700_000_000)
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": "2023-02-29T00:00:00Z"})),
            None
        );
        assert_eq!(
            parse_timestamp(&json!({"timestamp": "2026-11-16T15:02:19"})),
            None
        );
        assert_eq!(parse_timestamp(&json!({"timestamp": -1})), None);
        assert_eq!(parse_timestamp(&json!({})), None);
    }
}
