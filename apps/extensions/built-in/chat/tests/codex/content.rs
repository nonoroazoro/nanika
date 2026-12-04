use super::*;
use serde_json::json;

#[test]
fn commentary_and_tool_results_use_the_same_native_identity() {
    let comment = decode(&json!({"type":"agentMessage","id":"comment","phase":"commentary","text":"Checking the files"})).unwrap();
    assert!(comment.activity);
    assert_eq!(comment.text, "Checking the files");
    let tool = decode(&json!({"type":"commandExecution","id":"tool","command":"rg needle","aggregatedOutput":"file.rs:42:needle","durationMs":1250,"exitCode":1,"status":"failed"})).unwrap();
    assert!(tool.text.contains("file.rs:42:needle"));
    assert!(tool.text.contains("Exit code: 1"));
    assert_eq!(tool.duration_ms, Some(1250));
    assert_eq!(
        tool.status,
        Some(nanika_extension_chat::ProviderToolStatus::Failed)
    );
}

#[test]
fn unsupported_activity_is_preserved_and_unknown_time_is_not_invented() {
    let message =
        decode(&json!({"type":"futureTool","id":"future","result":{"hello":"world"}})).unwrap();
    assert!(message.text.contains("world"));
    assert!(message.timestamp.is_none());
}

#[test]
fn images_keep_neighboring_text_and_fail_independently() {
    let message = decode(&json!({"type":"userMessage","id":"user","content":[
        {"type":"text","text":"Before"},
        {"type":"image","url":"data:image/svg+xml;base64,PHN2Zz4="},
        {"type":"text","text":"After"},
        {"type":"image","url":"https://example.com/image.png"}
    ]}))
    .unwrap();
    assert!(message.text.starts_with("Before\n[Image unavailable:"));
    assert!(message.text.ends_with("After"));
    assert_eq!(message.attachments.len(), 1);
    assert_eq!(
        message.attachments[0].source,
        "https://example.com/image.png"
    );
}

#[test]
fn local_images_are_read_as_bounded_immutable_previews() {
    let image = image::DynamicImage::new_rgba8(2, 2);
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let directory = std::env::temp_dir().join(format!("nanika-image-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("fixture.png");
    std::fs::write(&path, png.get_ref()).unwrap();
    let message = decode(
        &json!({"type":"userMessage","id":"image","content":[{"type":"localImage","path":path}]})
    )
    .unwrap();
    let viewed = decode(&json!({"type":"imageView","id":"viewed","path":path})).unwrap();
    assert!(viewed.activity);
    assert_eq!(viewed.role, ConversationMessageRole::Tool);
    assert!(viewed.summary.is_some());
    assert_eq!(viewed.attachments[0].source, message.attachments[0].source);
    std::fs::remove_dir_all(directory).unwrap();
    assert!(message.text.is_empty());
    let source = &message.attachments[0].source;
    assert!(source.starts_with("data:image/png;base64,"));
    assert_eq!(
        STANDARD.decode(source.split_once(',').unwrap().1).unwrap(),
        png.into_inner()
    );
}

#[test]
fn mismatched_mime_and_unbounded_dimensions_are_not_published() {
    let image = image::DynamicImage::new_rgb8(1, 1);
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let source = format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(png.into_inner())
    );
    assert!(_image(&json!({"type":"image","url":source})).is_err());
    assert!(_image(&json!({"type":"image","url":"file:///etc/passwd"})).is_err());
}

#[test]
fn native_item_and_page_times_are_milliseconds_not_seconds() {
    let message = decode(&json!({"type":"agentMessage","id":"timed","text":"Hello","startedAtMs":1700000000123_i64,"completedAtMs":1700000002123_i64})).unwrap();
    assert_eq!(message.timestamp, Some(1700000000));
    assert_eq!(
        timestamp(&json!({"completedAtMs":1700000002123_i64})),
        Some(1700000002)
    );
    assert_eq!(
        timestamp(&json!({"startedAt":1700000000})),
        Some(1700000000)
    );
    assert_eq!(timestamp(&json!({"startedAtMs":-1})), None);
    assert_eq!(timestamp(&json!({"startedAtMs":i64::MAX})), None);
}

#[test]
fn activity_summaries_use_native_action_metadata_without_dumping_arguments() {
    for (item, expected) in [
        (
            json!({"type":"commandExecution","id":"run","command":"pnpm --version"}),
            "conversation-activity-ran"
        ),
        (
            json!({"type":"commandExecution","id":"read","command":"cat src/main.rs","commandActions":[{"type":"read","name":"main.rs","path":"src/main.rs"}]}),
            "conversation-activity-explored"
        ),
        (
            json!({"type":"webSearch","id":"search","query":"native timing"}),
            "conversation-activity-searched"
        ),
        (
            json!({"type":"dynamicToolCall","id":"tool","tool":"inspect","arguments":{"secret":"not a summary"}}),
            "conversation-activity-used"
        )
    ] {
        let message = decode(&item).unwrap();
        let summary = serde_json::to_value(message.summary.unwrap()).unwrap();
        assert_eq!(summary["message"], expected);
        assert!(!summary.to_string().contains("secret"));
    }
    let command = "x".repeat(10000);
    let message =
        decode(&json!({"type":"commandExecution","id":"long","command":command})).unwrap();
    let summary = serde_json::to_value(message.summary.unwrap()).unwrap();
    assert_eq!(
        summary["args"]["detail"].as_str().unwrap().chars().count(),
        201
    );
    let commentary = decode(
        &json!({"type":"agentMessage","id":"comment","phase":"commentary","text":"Checking"})
    )
    .unwrap();
    assert!(commentary.summary.is_none());
}

/// Opt-in, read-only replay of an RPC capture through the production decoder.
#[test]
#[ignore = "requires NANIKA_NATIVE_CAPTURE and NANIKA_BROWSER_FIXTURE paths"]
fn export_native_capture_for_browser() {
    let input = std::env::var("NANIKA_NATIVE_CAPTURE").unwrap();
    let output = std::env::var("NANIKA_BROWSER_FIXTURE").unwrap();
    let capture: serde_json::Value =
        serde_json::from_slice(&std::fs::read(input).unwrap()).unwrap();
    let mut messages = Vec::new();
    for row in capture["rows"].as_array().unwrap().iter().rev() {
        let mut message = decode(&row["item"]).unwrap();
        message.turn_id = row["turnId"].as_str().map(str::to_owned);
        message.timestamp = message.timestamp.or_else(|| timestamp(row));
        messages.push(serde_json::json!({
            "id":message.id,"role":message.role,"text":message.text,
            "details": {"activity":message.activity,"turnId":message.turn_id,
                "timestamp":message.timestamp,"durationMs":message.duration_ms,
                "turnDurationMs":null,"summary":message.summary,"attachments":[]}
        }));
    }
    std::fs::write(output, serde_json::to_vec(&messages).unwrap()).unwrap();
}

#[test]
fn native_text_is_preserved_beyond_the_old_display_limit() {
    let text = "中文 text\n".repeat(160_000);
    assert!(text.len() > 1_048_576);
    let message = decode(&json!({"type":"agentMessage", "id":"large", "text":text})).unwrap();
    assert_eq!(message.text, text);
}

#[test]
fn image_generation_sniffs_jpeg_without_assuming_png() {
    use image::{ImageEncoder, codecs::jpeg::JpegEncoder};
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .write_image(&[255, 0, 0], 1, 1, image::ExtendedColorType::Rgb8)
        .unwrap();
    let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, jpeg);
    let message = decode(&json!({
        "type": "imageGeneration",
        "id": "img-gen",
        "result": encoded
    }))
    .unwrap();
    assert_eq!(message.attachments.len(), 1);
    assert!(
        message.attachments[0]
            .source
            .starts_with("data:image/jpeg;base64,")
    );
}

#[test]
fn local_image_rejects_relative_path() {
    let message = decode(&json!({
        "type": "imageView",
        "id": "img-rel",
        "path": "relative/image.png"
    }))
    .unwrap();
    assert!(message.attachments.is_empty());
    assert!(message.text.contains("image path must be absolute"));
}
