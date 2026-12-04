use crate::{MessageAttachment, ProviderMessage};
use base64::{Engine, engine::general_purpose::STANDARD};
use nanika_protocol::ConversationMessageRole;
use serde_json::Value;
use std::io::{self, Read};

/// Native item and paginated envelope times are milliseconds; turn times are seconds.
pub(super) fn timestamp(value: &Value) -> Option<i64> {
    ["startedAtMs", "completedAtMs"]
        .into_iter()
        .filter_map(|key| value.get(key).and_then(Value::as_i64))
        .find(|value| (0..=253_402_300_799_999).contains(value))
        .map(|value| value / 1000)
        .or_else(|| {
            value
                .get("startedAt")
                .and_then(Value::as_i64)
                .filter(|value| (0..=253_402_300_799).contains(value))
        })
}

/// The only native item decoder. Live snapshots, replay and paged history share it.
pub(super) fn decode(item: &Value) -> io::Result<ProviderMessage> {
    let kind = super::updates::string(item, "type")?;
    let role = match kind {
        "userMessage" => ConversationMessageRole::User,
        "agentMessage" => ConversationMessageRole::Assistant,
        _ => ConversationMessageRole::Tool
    };
    let mut message = ProviderMessage::new(
        super::updates::identifier(item, "id")?.into(),
        role,
        String::new()
    );
    if role == ConversationMessageRole::Tool {
        use nanika_extension_chat::ProviderToolStatus;
        message.status = Some(match item.get("status").and_then(Value::as_str) {
            Some("failed" | "declined") => ProviderToolStatus::Failed,
            Some("inProgress" | "in_progress") => ProviderToolStatus::InProgress,
            _ => ProviderToolStatus::Completed
        });
    }
    message.activity = role == ConversationMessageRole::Tool
        || item.get("phase").and_then(Value::as_str) == Some("commentary");
    message.summary = super::activity::summary(item);
    message.timestamp = timestamp(item);
    message.duration_ms = item
        .get("durationMs")
        .and_then(Value::as_u64)
        .filter(|value| *value <= 604_800_000);
    match kind {
        "userMessage" => {
            for block in item
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => _append(
                        &mut message.text,
                        block.get("text").and_then(Value::as_str).unwrap_or("")
                    ),
                    Some("image" | "localImage") => _attach(&mut message, block),
                    Some("skill" | "mention") => _append(
                        &mut message.text,
                        block.get("name").and_then(Value::as_str).unwrap_or("")
                    ),
                    _ => _append(&mut message.text, &block.to_string())
                }
            }
        }
        "agentMessage" | "plan" => {
            message.text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into()
        }
        "reasoning" => {
            for text in ["summary", "content"]
                .iter()
                .flat_map(|key| {
                    item.get(key)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                })
                .filter_map(Value::as_str)
            {
                _append(&mut message.text, text);
            }
        }
        "commandExecution" => {
            _append(
                &mut message.text,
                item.get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("Command")
            );
            _append(
                &mut message.text,
                item.get("aggregatedOutput")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            );
            if let Some(code) = item.get("exitCode").and_then(Value::as_i64) {
                _append(&mut message.text, &format!("Exit code: {code}"));
            }
        }
        "imageView" => _attach(
            &mut message,
            &serde_json::json!({"type":"localImage","path":item.get("path")})
        ),
        "imageGeneration" => {
            if let Some(path) = item.get("savedPath").and_then(Value::as_str) {
                _attach(
                    &mut message,
                    &serde_json::json!({"type":"localImage","path":path})
                );
            } else if let Some(data) = item.get("result").and_then(Value::as_str) {
                _attach(
                    &mut message,
                    &serde_json::json!({"type":"encodedImage","data":data})
                );
            }
        }
        // Preserve unknown native activity as readable data instead of silently dropping it.
        _ => message.text = serde_json::to_string_pretty(item)?
    }
    Ok(message)
}

pub(super) fn size(message: &ProviderMessage) -> usize {
    message.text.len()
        + message
            .attachments
            .iter()
            .map(|attachment| attachment.source.len())
            .sum::<usize>()
}

fn _append(text: &mut String, value: &str) {
    if value.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(value);
}

fn _attach(message: &mut ProviderMessage, block: &Value) {
    if message.attachments.len() >= 8 || size(message) >= 4_194_304 {
        _append(&mut message.text, "[Image omitted: display limit reached]");
        return;
    }
    match _image(block) {
        Ok(source) if size(message) + source.len() <= 4_194_304 => {
            message.attachments.push(MessageAttachment {
                label: "Image".into(),
                source
            })
        }
        Ok(_) => _append(&mut message.text, "[Image omitted: display limit reached]"),
        Err(error) => _append(&mut message.text, &format!("[Image unavailable: {error}]"))
    }
}

fn _image(block: &Value) -> io::Result<String> {
    let kind = block.get("type").and_then(Value::as_str);
    let (bytes, mime) = if kind == Some("localImage") {
        let path = super::updates::string(block, "path")?;
        let candidate = std::path::Path::new(path);
        if !candidate.is_absolute() {
            return Err(io::Error::other("image path must be absolute"));
        }
        if !std::fs::metadata(candidate)?.is_file() {
            return Err(io::Error::other("not a regular file"));
        }
        let file = std::fs::File::open(candidate)?;
        let mut bytes = Vec::new();
        file.take(8_388_609).read_to_end(&mut bytes)?;
        (bytes, None)
    } else if kind == Some("encodedImage") {
        let data = super::updates::string(block, "data")?;
        if data.len() > 11_200_000 {
            return Err(io::Error::other("image exceeds display limit"));
        }
        (STANDARD.decode(data).map_err(io::Error::other)?, None)
    } else {
        let url = super::updates::string(block, "url")?;
        if (url.starts_with("https://") || url.starts_with("http://"))
            && url.len() <= 8192
            && !url.chars().any(char::is_control)
        {
            return Ok(url.into());
        }
        if url.len() > 11_200_000 {
            return Err(io::Error::other("image exceeds display limit"));
        }
        let (prefix, value) = url
            .split_once(',')
            .ok_or_else(|| io::Error::other("unsupported image source"))?;
        let mime = prefix
            .strip_prefix("data:")
            .and_then(|prefix| prefix.strip_suffix(";base64"))
            .ok_or_else(|| io::Error::other("unsupported image encoding"))?;
        (
            STANDARD.decode(value).map_err(io::Error::other)?,
            Some(mime)
        )
    };
    if bytes.len() > 8_388_608 {
        return Err(io::Error::other("image exceeds display limit"));
    }
    let format = image::guess_format(&bytes).map_err(io::Error::other)?;
    let actual = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::WebP => "image/webp",
        _ => return Err(io::Error::other("unsupported image format"))
    };
    if mime.is_some_and(|mime| mime != actual) {
        return Err(io::Error::other("image format mismatch"));
    }
    let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(io::Error::other)?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16_777_216 {
        return Err(io::Error::other("image dimensions exceed display limit"));
    }
    if bytes.len() <= 786_000 {
        return Ok(format!("data:{actual};base64,{}", STANDARD.encode(bytes)));
    }
    // The shared immutable delivery lane is bounded to 1 MiB. Large images become
    // previews in memory; the provider-owned original is never rewritten.
    let decoded = image::load_from_memory_with_format(&bytes, format).map_err(io::Error::other)?;
    for edge in [1600, 1200, 800, 400] {
        let preview = decoded.thumbnail(edge, edge);
        let mut output = std::io::Cursor::new(Vec::new());
        preview
            .write_to(&mut output, image::ImageFormat::Png)
            .map_err(io::Error::other)?;
        if output.get_ref().len() <= 786_000 {
            return Ok(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(output.into_inner())
            ));
        }
    }
    Err(io::Error::other("image preview exceeds display limit"))
}

#[cfg(test)]
#[path = "../../tests/codex/content.rs"]
mod tests;
