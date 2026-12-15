use super::*;
use serde_json::json;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

fn _temp_root(label: &str) -> PathBuf {
    let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "nanika-claude-history-{label}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn _run_history(root: &Path, query: &str, cursor: Option<&str>) -> io::Result<ProviderHistoryPage> {
    let (mut tx, rx) = futures_channel::mpsc::channel(4);
    tx.try_send(SessionCommand::History {
        query: query.into(),
        cursor: cursor.map(str::to_owned)
    })
    .unwrap();
    tx.close_channel();
    let pages = std::cell::RefCell::new(Vec::new());
    futures_lite::future::block_on(run(
        root,
        rx,
        |event| {
            if let SessionEvent::History(page) = event {
                pages.borrow_mut().push(page?);
            }
            Ok(())
        },
        Arc::new(AtomicBool::new(false))
    ))?;
    pages
        .into_inner()
        .into_iter()
        .next()
        .map(|page| *page)
        .ok_or_else(|| io::Error::other("missing history page"))
}

fn _run_replay(
    root: &Path,
    session_id: &str,
    cancel: Arc<AtomicBool>
) -> io::Result<Vec<SessionEvent>> {
    futures_lite::future::block_on(async move {
        let mut handle = replay_transcript_async(root.to_path_buf(), session_id.into(), cancel)?;
        let mut events = Vec::new();
        while let Some(event) = handle.events.next().await {
            events.push(event);
        }
        handle.finish().await?;
        Ok(events)
    })
}

#[test]
fn scans_projects_respecting_title_precedence_and_query_filtering() {
    let root = _temp_root("scan");
    let project = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project).unwrap();

    let repo_dir = std::env::temp_dir().join("repo");
    let other_dir = std::env::temp_dir().join("other");
    fs::write(
        project.join("sess-custom.jsonl"),
        format!(
            "{}\n{}\n{}\n",
            json!({"type":"user","sessionId":"sess-custom","cwd":repo_dir,"message":{"role":"user","content":"initial question"}}),
            json!({"type":"summary","summary":"Summary Title"}),
            json!({"customTitle":"Pinned Custom Title","aiTitle":"AI Title"})
        )
    )
    .unwrap();
    fs::write(
        project.join("sess-prompt.jsonl"),
        format!(
            "{}\n{}\n",
            json!({"type":"user","isMeta":true,"sessionId":"sess-prompt","cwd":repo_dir,"message":{"role":"user","content":"<command-name>/help</command-name>"}}),
            json!({"type":"user","sessionId":"sess-prompt","cwd":other_dir,"message":{"role":"user","content":"Fix the auth bug"}})
        )
    )
    .unwrap();
    fs::write(
        project.join("agent-subagent.jsonl"),
        format!(
            "{}\n",
            json!({"type":"user","sessionId":"agent-subagent","cwd":repo_dir,"message":{"role":"user","content":"ignore me"}})
        )
    )
    .unwrap();

    let all = _run_history(&root, "", None).unwrap();
    assert_eq!(all.sessions.len(), 2);
    let custom = all
        .sessions
        .iter()
        .find(|entry| entry.session_id == "sess-custom")
        .unwrap();
    assert_eq!(custom.title.as_deref(), Some("Pinned Custom Title"));
    let prompt = all
        .sessions
        .iter()
        .find(|entry| entry.session_id == "sess-prompt")
        .unwrap();
    assert_eq!(prompt.title.as_deref(), Some("Fix the auth bug"));

    let filtered = _run_history(&root, "auth", None).unwrap();
    assert_eq!(filtered.sessions.len(), 1);
    assert_eq!(filtered.sessions[0].session_id, "sess-prompt");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn replay_transcript_emits_title_and_merged_tool_results() {
    let root = _temp_root("replay");
    let project = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project).unwrap();

    fs::write(
        project.join("sess-replay.jsonl"),
        format!(
            "{}\n{}\n{}\n{}\n",
            json!({"type":"user","uuid":"u1","sessionId":"sess-replay","cwd":std::env::temp_dir().join("repo"),"message":{"role":"user","content":"Run tests"}}),
            json!({"type":"assistant","uuid":"a1","message":{"id":"msg_1","content":[{"type":"thinking","thinking":"Thinking..."},{"type":"tool_use","id":"tool_1","name":"Bash","input":{"command":"cargo test"}},{"type":"text","text":"All good."}]}}),
            json!({"type":"user","uuid":"u2","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tool_1","is_error":false,"content":"ok"}]}}),
            json!({"aiTitle":"Test Run Summary"})
        )
    )
    .unwrap();

    let events = _run_replay(
        &root,
        "sess-replay",
        Arc::new(std::sync::atomic::AtomicBool::new(false))
    )
    .unwrap();
    let messages: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            SessionEvent::Message {
                message, append, ..
            } => Some((message, *append)),
            _ => None
        })
        .collect();
    assert!(messages.iter().all(|(_, append)| !*append));
    assert!(messages.iter().any(|(m, _)| m.text == "Run tests"));
    assert!(messages.iter().any(|(m, _)| m.text == "Thinking..."));
    assert!(messages.iter().any(|(m, _)| m.id == "claude-tool-tool_1"
        && m.status == Some(crate::ProviderToolStatus::Completed)));
    assert!(messages.iter().any(|(m, _)| m.text == "All good."));
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::Title { title: Some(title), .. } if title == "Test Run Summary"
    )));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn replay_skips_oversized_and_sidechain_lines_deduplicates_frames_and_respects_cancel() {
    let root = _temp_root("replay-safety");
    let project_dir = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project_dir).unwrap();
    let oversized_text = "x".repeat(4 * 1024 * 1024 + 256);
    let oversized_line = json!({"type":"assistant","uuid":"big","message":{"id":"msg_big","content":[{"type":"text","text":oversized_text}]}});
    fs::write(
        project_dir.join("sess-safe.jsonl"),
        format!(
            "{}\n{}\n{}\n{}\n{}\n",
            json!({"type":"assistant","isSidechain":true,"uuid":"side1","message":{"id":"msg_side","content":[{"type":"text","text":"Hidden sidechain"}]}}),
            oversized_line,
            json!({"type":"assistant","uuid":"a1","message":{"id":"msg_1","content":[{"type":"text","text":"Part one"}]}}),
            json!({"type":"assistant","uuid":"a2","message":{"id":"msg_1","content":[{"type":"text","text":"Part one"},{"type":"tool_use","id":"tool_1","name":"Read","input":{"file_path":std::env::temp_dir().join("a.rs")}}]}}),
            json!({"type":"assistant","uuid":"a3","message":{"id":"msg_1","content":[{"type":"text","text":"Part two"}]}}),
        )
    )
    .unwrap();

    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let events = _run_replay(&root, "sess-safe", Arc::clone(&cancel)).unwrap();
    let texts: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            SessionEvent::Message { message, .. } => {
                Some((message.id.as_str(), message.text.as_str()))
            }
            _ => None
        })
        .collect();
    assert!(
        !texts
            .iter()
            .any(|(_, text)| text.contains("Hidden sidechain"))
    );
    assert_eq!(
        texts.iter().filter(|(_, text)| *text == "Part one").count(),
        1
    );
    assert_eq!(
        texts.iter().filter(|(_, text)| *text == "Part two").count(),
        1
    );
    assert!(texts.iter().any(|(id, _)| *id == "claude-tool-tool_1"));

    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let Err(err) = _run_replay(&root, "sess-safe", Arc::clone(&cancel)) else {
        panic!("cancelled replay must fail");
    };
    assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
    assert!(
        _run_replay(
            &root,
            "../evil",
            Arc::new(std::sync::atomic::AtomicBool::new(false))
        )
        .is_err()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn oversized_cursor_returns_empty_and_replay_finish_without_draining_preserves_interrupted() {
    let root = _temp_root("overflow-and-finish");
    let project_dir = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project_dir).unwrap();
    let mut lines = String::new();
    for i in 0..45 {
        lines.push_str(&format!(
            "{}\n",
            json!({"type":"assistant","uuid":format!("a-{i}"),"message":{"id":format!("msg-{i}"),"content":[{"type":"text","text":format!("Message {i}")}]}})
        ));
    }
    fs::write(project_dir.join("sess-many.jsonl"), lines).unwrap();

    let max_cursor = usize::MAX.to_string();
    let page = _run_history(&root, "", Some(&max_cursor)).unwrap();
    assert!(page.sessions.is_empty());
    assert!(page.next_cursor.is_none());

    // Calling finish() without draining >32 events must not deadlock, and external cancel yields Interrupted.
    let cancel = Arc::new(AtomicBool::new(false));
    let mut replay =
        replay_transcript_async(root.clone(), "sess-many".into(), Arc::clone(&cancel)).unwrap();
    futures_lite::future::block_on(async {
        let first = replay.events.next().await;
        assert!(first.is_some());
        cancel.store(true, Ordering::Release);
        let outcome = replay.finish().await;
        if let Err(err) = outcome {
            assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        }
    });

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn replay_preserves_native_timestamps_and_leaves_absent_timestamps_none() {
    let root = _temp_root("replay-timestamps");
    let project_dir = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project_dir).unwrap();
    fs::write(
        project_dir.join("sess-ts.jsonl"),
        format!(
            "{}\n{}\n{}\n",
            json!({
                "type": "user",
                "uuid": "u1",
                "timestamp": "2026-11-16T15:02:11.204Z",
                "sessionId": "sess-ts",
                "cwd": std::env::temp_dir().join("repo"),
                "message": {"role": "user", "content": "With timestamp"}
            }),
            json!({
                "type": "assistant",
                "uuid": "a1",
                "timestamp": "2026-11-16T15:02:19.877Z",
                "message": {"id": "msg_1", "content": [{"type": "text", "text": "Reply with timestamp"}]}
            }),
            json!({
                "type": "assistant",
                "uuid": "a2",
                "message": {"id": "msg_2", "content": [{"type": "text", "text": "Reply without timestamp"}]}
            })
        )
    )
    .unwrap();

    let events = _run_replay(
        &root,
        "sess-ts",
        Arc::new(std::sync::atomic::AtomicBool::new(false))
    )
    .unwrap();

    let messages: Vec<_> = events
        .into_iter()
        .filter_map(|event| match event {
            SessionEvent::Message { message, .. } => Some(message),
            _ => None
        })
        .collect();
    assert_eq!(
        messages
            .iter()
            .find(|m| m.text == "With timestamp")
            .unwrap()
            .timestamp,
        Some(1_794_841_331)
    );
    assert_eq!(
        messages
            .iter()
            .find(|m| m.text == "Reply with timestamp")
            .unwrap()
            .timestamp,
        Some(1_794_841_339)
    );
    assert_eq!(
        messages
            .iter()
            .find(|m| m.text == "Reply without timestamp")
            .unwrap()
            .timestamp,
        None
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn replay_skips_api_error_assistant_frames() {
    let root = _temp_root("replay-skip-api-err");
    let project_dir = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project_dir).unwrap();
    fs::write(
        project_dir.join("sess-api-err.jsonl"),
        format!(
            "{}\n{}\n",
            json!({
                "type": "user",
                "uuid": "u1",
                "message": {"role": "user", "content": "hi"}
            }),
            json!({
                "type": "assistant",
                "isApiErrorMessage": true,
                "uuid": "a-err",
                "message": {"id": "msg_err", "content": [{"type": "text", "text": "API Error: Connection refused (ECONNREFUSED)"}]}
            })
        )
    )
    .unwrap();

    let events = _run_replay(
        &root,
        "sess-api-err",
        Arc::new(std::sync::atomic::AtomicBool::new(false))
    )
    .unwrap();

    assert!(!events.iter().any(|event| matches!(
        event,
        SessionEvent::Message { message, .. }
            if message.role == nanika_protocol::ConversationMessageRole::Assistant
    )));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn large_transcript_uses_head_tail_window_and_cold_replay_emits_fallback_title() {
    let root = _temp_root("head-tail-fallback-title");
    let project_dir = root.join("projects").join("-tmp-repo");
    fs::create_dir_all(&project_dir).unwrap();
    let ws = std::env::temp_dir();

    // Cold-start replay without customTitle/summary falls back to first user preview.
    let cold_file = project_dir.join("sess-cold.jsonl");
    fs::write(
        &cold_file,
        format!(
            "{}\n{}\n",
            json!({
                "type": "user",
                "uuid": "u-cold",
                "cwd": ws,
                "message": {"role": "user", "content": "Investigate memory leak"}
            }),
            json!({
                "type": "assistant",
                "uuid": "a-cold",
                "message": {"id": "m-cold", "content": [{"type": "text", "text": "Checking"}]}
            })
        )
    )
    .unwrap();
    let events = _run_replay(&root, "sess-cold", Arc::new(AtomicBool::new(false))).unwrap();
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::Title { title: Some(title), .. } if title == "Investigate memory leak"
    )));

    // Oversized transcript >1.5 MiB discovers head cwd + trailing customTitle without full scan.
    let huge_file = project_dir.join("sess-huge.jsonl");
    let mut content = format!(
        "{}\n",
        json!({
            "type": "user",
            "uuid": "u-1",
            "cwd": ws,
            "message": {"role": "user", "content": "Initial prompt"}
        })
    );
    let pad_line = format!(
        "{}\n",
        json!({"type": "progress", "uuid": "p", "data": "x".repeat(4000)})
    );
    while content.len() < 1_700_000 {
        content.push_str(&pad_line);
    }
    content.push_str(&format!("{}\n", json!({"customTitle": "Late Tail Title"})));
    fs::write(&huge_file, content).unwrap();

    let page = _run_history(&root, "Late Tail Title", None).unwrap();
    assert_eq!(page.sessions.len(), 1);
    assert_eq!(page.sessions[0].title.as_deref(), Some("Late Tail Title"));

    // Mid-large transcript (1.0–1.5 MiB) also scans trailing metadata beyond the 1 MiB head cap.
    let mid_file = project_dir.join("sess-mid-large.jsonl");
    let mut mid_content = format!(
        "{}\n",
        json!({
            "type": "user",
            "uuid": "u-mid",
            "cwd": ws,
            "message": {"role": "user", "content": "Initial mid prompt"}
        })
    );
    while mid_content.len() < 1_250_000 {
        mid_content.push_str(&pad_line);
    }
    mid_content.push_str(&format!(
        "{}\n",
        json!({"customTitle": "Mid Gap Tail Title"})
    ));
    fs::write(&mid_file, mid_content).unwrap();

    let mid_page = _run_history(&root, "Mid Gap Tail Title", None).unwrap();
    assert_eq!(mid_page.sessions.len(), 1);
    assert_eq!(
        mid_page.sessions[0].title.as_deref(),
        Some("Mid Gap Tail Title")
    );

    #[cfg(unix)]
    {
        let symlink_root = _temp_root("symlink-projects");
        let target_projects = _temp_root("symlink-target");
        fs::create_dir_all(&symlink_root).unwrap();
        fs::create_dir_all(&target_projects).unwrap();
        std::os::unix::fs::symlink(&target_projects, symlink_root.join("projects")).unwrap();
        let sym_page = _run_history(&symlink_root, "", None).unwrap();
        assert!(sym_page.sessions.is_empty());
        let _ = fs::remove_dir_all(&symlink_root);
        let _ = fs::remove_dir_all(&target_projects);
    }

    let _ = fs::remove_dir_all(&root);
}
