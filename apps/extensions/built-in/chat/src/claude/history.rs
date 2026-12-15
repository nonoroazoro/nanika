use crate::{
    ProviderHistoryEntry, ProviderHistoryPage, adapter_support, compact_excerpt,
    session::{SessionCommand, SessionEvent}
};
use futures_channel::mpsc::Receiver;
use futures_lite::StreamExt;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering}
    },
    task::Poll,
    time::{Duration, Instant, SystemTime}
};

const MAX_SCAN_FILES: usize = 300;
const MAX_SUMMARY_CACHE_ENTRIES: usize = 600;
const PAGE_SIZE: usize = 30;
const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SUMMARY_HEAD_BYTES: u64 = 1_048_576;
const MAX_SUMMARY_TAIL_BYTES: u64 = 524_288;
const MAX_REPLAY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REPLAY_MESSAGES: usize = 32_768;
const REPLAY_MAX_DURATION: Duration = Duration::from_secs(60);

type CachedSummary = (SystemTime, u64, Option<ProviderHistoryEntry>);

fn _summary_cache() -> &'static Mutex<HashMap<PathBuf, CachedSummary>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedSummary>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Default)]
struct TitleCandidates {
    custom_title: Option<String>,
    ai_title: Option<String>,
    summary_title: Option<String>,
    fallback_prompt: Option<String>
}

impl TitleCandidates {
    fn observe_meta(&mut self, entry: &Value) -> bool {
        if let Some(title) = _clean_title(entry.get("customTitle").and_then(Value::as_str)) {
            self.custom_title = Some(title);
            return true;
        }
        if let Some(title) = _clean_title(entry.get("aiTitle").and_then(Value::as_str)) {
            self.ai_title = Some(title);
            return true;
        }
        if entry.get("type").and_then(Value::as_str) == Some("summary") {
            if let Some(title) = _clean_title(entry.get("summary").and_then(Value::as_str)) {
                self.summary_title = Some(title);
            }
            return true;
        }
        false
    }

    fn resolve(self) -> Option<String> {
        self.custom_title
            .or(self.ai_title)
            .or(self.summary_title)
            .or(self.fallback_prompt)
    }
}

enum LineRead {
    Eof,
    Line,
    SkippedTooLong
}

struct _HistoryScanGuard {
    local_cancel: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>
}

impl Drop for _HistoryScanGuard {
    fn drop(&mut self) {
        self.local_cancel.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(super) async fn run(
    data_root: &Path,
    mut commands: Receiver<SessionCommand>,
    events: impl Fn(SessionEvent) -> io::Result<()>,
    cancel: Arc<AtomicBool>
) -> io::Result<()> {
    let data_root = data_root.to_path_buf();
    while let Some(command) = commands.next().await {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if let SessionCommand::History { query, cursor } = command {
            let root = data_root.clone();
            let cancel_flag = Arc::clone(&cancel);
            let local_cancel = Arc::new(AtomicBool::new(false));
            let worker_local_cancel = Arc::clone(&local_cancel);
            let (done_tx, done_rx) = futures_channel::oneshot::channel();
            let thread = std::thread::Builder::new()
                .name("chat-claude-history-scan".into())
                .spawn(move || {
                    let is_cancelled = || {
                        cancel_flag.load(Ordering::Acquire)
                            || worker_local_cancel.load(Ordering::Acquire)
                    };
                    let page =
                        _list_history_cancellable(&root, &query, cursor.as_deref(), &is_cancelled)
                            .map(Box::new);
                    let _ = done_tx.send(page);
                })?;
            let _guard = _HistoryScanGuard {
                local_cancel,
                thread: Some(thread)
            };
            let Ok(page) = done_rx.await else {
                break;
            };
            if cancel.load(Ordering::Acquire) {
                break;
            }
            events(SessionEvent::History(page)).map_err(io::Error::other)?;
        }
    }
    Ok(())
}

fn _list_history_cancellable(
    data_root: &Path,
    query: &str,
    cursor: Option<&str>,
    is_cancelled: &impl Fn() -> bool
) -> io::Result<ProviderHistoryPage> {
    let offset = cursor
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if offset >= MAX_SCAN_FILES {
        return Ok(ProviderHistoryPage::new(Vec::new()));
    }
    let mut files = _collect_session_files(data_root, is_cancelled)?;
    files.sort_by_key(|entry| std::cmp::Reverse(entry.1));

    let needle = query.trim().to_ascii_lowercase();
    let mut entries = Vec::new();
    for (path, modified, len) in files.into_iter().take(MAX_SCAN_FILES) {
        if is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Claude Code history scan cancelled."
            ));
        }
        let Some(entry) = _summarize_file(&path, modified, len, is_cancelled) else {
            continue;
        };
        if !adapter_support::matches_history_query(
            &needle,
            &[
                entry.title.as_deref(),
                Some(entry.cwd.to_string_lossy().as_ref()),
                Some(&entry.session_id)
            ]
        ) {
            continue;
        }
        entries.push(entry);
        if entries.len() > offset.saturating_add(PAGE_SIZE) {
            break;
        }
    }

    if offset >= entries.len() {
        return Ok(ProviderHistoryPage::new(Vec::new()));
    }
    let end = offset.saturating_add(PAGE_SIZE).min(entries.len());
    let next_cursor = (end < entries.len()).then(|| end.to_string());
    let sessions = entries.drain(offset..end).collect();
    Ok(ProviderHistoryPage {
        sessions,
        next_cursor
    })
}

fn _replay_transcript_with(
    data_root: &Path,
    session_id: &str,
    is_cancelled: &impl Fn() -> bool,
    events: &impl Fn(SessionEvent) -> io::Result<()>
) -> io::Result<()> {
    let Some(path) = _find_session_file(data_root, session_id, is_cancelled)? else {
        return Ok(());
    };
    let (file, _) = match _open_verified_file(&path) {
        Ok(opened) => opened,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(()),
        Err(error) => return Err(error)
    };
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut line_index = 0usize;
    let mut bytes_read = 0u64;
    let mut emitted_messages = 0usize;
    let started = Instant::now();
    let mut titles = TitleCandidates::default();
    let mut content = super::content::TurnContentState::default();

    loop {
        if is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Claude Code transcript replay cancelled."
            ));
        }
        if bytes_read >= MAX_REPLAY_BYTES
            || emitted_messages >= MAX_REPLAY_MESSAGES
            || started.elapsed() >= REPLAY_MAX_DURATION
        {
            break;
        }
        line.clear();
        match _read_bounded_line(&mut reader, &mut line)? {
            LineRead::Eof => break,
            LineRead::SkippedTooLong => {
                bytes_read = bytes_read.saturating_add(MAX_LINE_BYTES as u64);
                line_index += 1;
                continue;
            }
            LineRead::Line => {}
        }
        bytes_read = bytes_read.saturating_add(line.len() as u64 + 1);
        line_index += 1;
        let Ok(entry) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        if titles.observe_meta(&entry) {
            continue;
        }
        if entry.get("isMeta").and_then(Value::as_bool) == Some(true)
            || entry.get("isSidechain").and_then(Value::as_bool) == Some(true)
            || entry.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        if titles.fallback_prompt.is_none()
            && entry.get("type").and_then(Value::as_str) == Some("user")
        {
            titles.fallback_prompt = _extract_user_preview(&entry);
        }
        // Use per-record uuid rather than /message/id because split assistant blocks share message.id.
        let unique_prefix = entry
            .get("uuid")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("replay-{line_index}"));

        let messages = match entry.get("type").and_then(Value::as_str) {
            Some("assistant") => content.process_assistant_replay(&entry, &unique_prefix),
            Some("user") => content.process_user(&entry, &unique_prefix, None, true),
            _ => Vec::new()
        };
        for (message, append) in messages {
            events(SessionEvent::Message {
                session: session_id.into(),
                message,
                append
            })?;
            emitted_messages += 1;
            if emitted_messages >= MAX_REPLAY_MESSAGES {
                break;
            }
        }
    }

    if let Some(title) = titles.resolve() {
        events(SessionEvent::Title {
            session: session_id.into(),
            title: Some(title)
        })?;
    }
    Ok(())
}

pub(super) struct ReplayStream {
    pub events: Receiver<SessionEvent>,
    done: Option<futures_channel::oneshot::Receiver<io::Result<()>>>,
    thread: Option<std::thread::JoinHandle<()>>,
    local_cancel: Arc<AtomicBool>
}

impl ReplayStream {
    pub(super) async fn finish(mut self) -> io::Result<()> {
        // Close the receiver before awaiting completion so a caller that stopped
        // draining `events` cannot deadlock the producer in channel-full retry.
        self.events.close();
        let outcome = if let Some(done) = self.done.take() {
            done.await.unwrap_or_else(|_| {
                Err(io::Error::other(
                    "Claude Code transcript replay worker closed unexpectedly."
                ))
            })
        } else {
            Ok(())
        };
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        outcome
    }
}

impl Drop for ReplayStream {
    fn drop(&mut self) {
        // Cancel only the replay task; callers may pass the long-lived session cancel flag.
        self.local_cancel.store(true, Ordering::Release);
        self.events.close();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(super) fn replay_transcript_async(
    data_root: PathBuf,
    session_id: String,
    session_cancel: Arc<AtomicBool>
) -> io::Result<ReplayStream> {
    let (events_tx, events_rx) = futures_channel::mpsc::channel(32);
    let (done_tx, done_rx) = futures_channel::oneshot::channel();
    let local_cancel = Arc::new(AtomicBool::new(false));
    let worker_local_cancel = Arc::clone(&local_cancel);
    let thread = std::thread::Builder::new()
        .name("chat-claude-replay".into())
        .spawn(move || {
            let is_cancelled = || {
                session_cancel.load(Ordering::Acquire)
                    || worker_local_cancel.load(Ordering::Acquire)
            };
            let sender = std::cell::RefCell::new(events_tx);
            let outcome =
                _replay_transcript_with(&data_root, &session_id, &is_cancelled, &|event| {
                    futures_lite::future::block_on(futures_lite::future::poll_fn(|cx| {
                        if is_cancelled() {
                            return Poll::Ready(Err(io::Error::new(
                                io::ErrorKind::Interrupted,
                                "Claude Code transcript replay cancelled."
                            )));
                        }
                        match sender.borrow_mut().poll_ready(cx) {
                            Poll::Pending => Poll::Pending,
                            Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
                            Poll::Ready(Err(error)) => Poll::Ready(Err(io::Error::new(
                                io::ErrorKind::BrokenPipe,
                                error.to_string()
                            )))
                        }
                    }))?;
                    if is_cancelled() {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "Claude Code transcript replay cancelled."
                        ));
                    }
                    sender.borrow_mut().start_send(event).map_err(|error| {
                        io::Error::new(io::ErrorKind::BrokenPipe, error.to_string())
                    })
                });
            let _ = done_tx.send(outcome);
        })?;
    Ok(ReplayStream {
        events: events_rx,
        done: Some(done_rx),
        thread: Some(thread),
        local_cancel
    })
}

fn _collect_session_files(
    data_root: &Path,
    is_cancelled: &impl Fn() -> bool
) -> io::Result<Vec<(PathBuf, SystemTime, u64)>> {
    let projects = data_root.join("projects");
    if !fs::symlink_metadata(&projects).is_ok_and(|meta| meta.file_type().is_dir()) {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for project in fs::read_dir(projects)? {
        if is_cancelled() {
            break;
        }
        let Ok(project) = project else {
            continue;
        };
        if !project.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let Ok(entries) = fs::read_dir(project.path()) else {
            continue;
        };
        for item in entries.flatten() {
            if is_cancelled() {
                break;
            }
            let path = item.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.ends_with(".jsonl") || name.starts_with("agent-") {
                continue;
            }
            if !item.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((path, modified, meta.len()));
        }
    }
    Ok(files)
}

fn _find_session_file(
    data_root: &Path,
    session_id: &str,
    is_cancelled: &impl Fn() -> bool
) -> io::Result<Option<PathBuf>> {
    if !super::protocol::is_valid_session_id(session_id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Claude Code session identifier"
        ));
    }
    let projects = data_root.join("projects");
    if !fs::symlink_metadata(&projects).is_ok_and(|meta| meta.file_type().is_dir()) {
        return Ok(None);
    }
    let filename = format!("{session_id}.jsonl");
    for project in fs::read_dir(projects)? {
        if is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Claude Code transcript lookup cancelled."
            ));
        }
        let Ok(project) = project else {
            continue;
        };
        if !project.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let candidate = project.path().join(&filename);
        if fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.file_type().is_file()) {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

fn _open_verified_file(path: &Path) -> io::Result<(fs::File, fs::Metadata)> {
    let link_meta = fs::symlink_metadata(path)?;
    if !link_meta.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Transcript path is not a regular file."
        ));
    }
    let file = fs::File::open(path)?;
    let opened_meta = file.metadata()?;
    if !opened_meta.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Opened transcript target is not a regular file."
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if link_meta.dev() != opened_meta.dev() || link_meta.ino() != opened_meta.ino() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Transcript file changed while opening."
            ));
        }
    }
    Ok((file, opened_meta))
}

fn _summarize_file(
    path: &Path,
    expected_modified: SystemTime,
    expected_len: u64,
    is_cancelled: &impl Fn() -> bool
) -> Option<ProviderHistoryEntry> {
    let stem = path.file_stem()?.to_str()?;
    if !super::protocol::is_valid_session_id(stem) {
        return None;
    }
    if let Ok(cache) = _summary_cache().lock()
        && let Some((cached_mod, cached_len, cached_entry)) = cache.get(path)
        && *cached_mod == expected_modified
        && *cached_len == expected_len
    {
        return cached_entry.clone();
    }
    let (file, meta) = _open_verified_file(path).ok()?;
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let len = meta.len();
    if let Ok(cache) = _summary_cache().lock()
        && let Some((cached_mod, cached_len, cached_entry)) = cache.get(path)
        && *cached_mod == modified
        && *cached_len == len
    {
        return cached_entry.clone();
    }

    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut cwd: Option<PathBuf> = None;
    let mut titles = TitleCandidates::default();

    let mut head_bytes = 0u64;
    let mut reached_eof = false;
    loop {
        if is_cancelled() {
            return None;
        }
        if head_bytes >= MAX_SUMMARY_HEAD_BYTES {
            break;
        }
        line.clear();
        match _read_bounded_line(&mut reader, &mut line) {
            Ok(LineRead::Eof) => {
                reached_eof = true;
                break;
            }
            Err(_) => return None,
            Ok(LineRead::SkippedTooLong) => {
                head_bytes = head_bytes.saturating_add(MAX_LINE_BYTES as u64);
                continue;
            }
            Ok(LineRead::Line) => {}
        }
        head_bytes = head_bytes.saturating_add(line.len() as u64 + 1);
        _observe_summary_line(&line, &mut cwd, &mut titles);
    }

    // Scan remaining tail of transcripts exceeding the head cap (including 1.0–1.5 MiB files)
    // so late custom/AI titles are still discovered.
    if !reached_eof {
        let Ok(current_pos) = reader.stream_position() else {
            return None;
        };
        let tail_start = len.saturating_sub(MAX_SUMMARY_TAIL_BYTES);
        if tail_start > current_pos {
            if reader.seek(SeekFrom::Start(tail_start)).is_err() {
                return None;
            }
            line.clear();
            match _read_bounded_line(&mut reader, &mut line) {
                Ok(LineRead::Line | LineRead::SkippedTooLong) => {}
                Ok(LineRead::Eof) => {}
                Err(_) => return None
            }
        }
        let mut tail_bytes = 0u64;
        while tail_bytes < MAX_SUMMARY_TAIL_BYTES.saturating_add(MAX_LINE_BYTES as u64) {
            if is_cancelled() {
                return None;
            }
            line.clear();
            match _read_bounded_line(&mut reader, &mut line) {
                Ok(LineRead::Eof) => break,
                Err(_) => return None,
                Ok(LineRead::SkippedTooLong) => {
                    tail_bytes = tail_bytes.saturating_add(MAX_LINE_BYTES as u64);
                    continue;
                }
                Ok(LineRead::Line) => {}
            }
            tail_bytes = tail_bytes.saturating_add(line.len() as u64 + 1);
            _observe_summary_line(&line, &mut cwd, &mut titles);
        }
    }

    let entry = cwd.map(|cwd| ProviderHistoryEntry {
        session_id: stem.to_owned(),
        cwd,
        title: titles.resolve()
    });
    if !is_cancelled()
        && let Ok(mut cache) = _summary_cache().lock()
    {
        if cache.len() >= MAX_SUMMARY_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(path.to_path_buf(), (modified, len, entry.clone()));
    }
    entry
}

fn _observe_summary_line(line: &[u8], cwd: &mut Option<PathBuf>, titles: &mut TitleCandidates) {
    let have_core = cwd.is_some() && titles.fallback_prompt.is_some();
    if have_core && !_may_contain_title_metadata(line) {
        return;
    }
    let Ok(entry) = serde_json::from_slice::<Value>(line) else {
        return;
    };
    if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    if cwd.is_none()
        && let Some(dir) = entry.get("cwd").and_then(Value::as_str)
    {
        let candidate = PathBuf::from(dir);
        if candidate.is_absolute() {
            *cwd = Some(candidate);
        }
    }
    let _ = titles.observe_meta(&entry);
    if titles.fallback_prompt.is_none()
        && entry.get("type").and_then(Value::as_str) == Some("user")
        && entry.get("isMeta").and_then(Value::as_bool) != Some(true)
    {
        titles.fallback_prompt = _extract_user_preview(&entry);
    }
}

fn _may_contain_title_metadata(line: &[u8]) -> bool {
    _contains_subslice(line, b"\"customTitle\"")
        || _contains_subslice(line, b"\"aiTitle\"")
        || _contains_subslice(line, b"\"summary\"")
}

fn _contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn _extract_user_preview(entry: &Value) -> Option<String> {
    let content = entry.pointer("/message/content")?;
    let raw = match content {
        Value::String(text) => text.as_str(),
        Value::Array(blocks) => blocks.iter().find_map(|block| {
            (block.get("type").and_then(Value::as_str) == Some("text"))
                .then(|| block.get("text").and_then(Value::as_str))
                .flatten()
        })?,
        _ => return None
    };
    _clean_title(Some(raw))
}

fn _clean_title(raw: Option<&str>) -> Option<String> {
    let text = raw?.trim();
    if text.is_empty() || text.starts_with("<local-command-") || text.starts_with("<command-name>")
    {
        return None;
    }
    let clean: String = compact_excerpt(text, 120)
        .chars()
        .filter(|ch| !ch.is_control())
        .collect();
    (!clean.trim().is_empty()).then_some(clean)
}

fn _read_bounded_line<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> io::Result<LineRead> {
    let mut total = 0usize;
    let mut skipping = false;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            return Ok(if skipping {
                LineRead::SkippedTooLong
            } else if total == 0 {
                LineRead::Eof
            } else {
                LineRead::Line
            });
        }
        if let Some(pos) = buf.iter().position(|byte| *byte == b'\n') {
            let take = pos + 1;
            if skipping || total + take > MAX_LINE_BYTES {
                reader.consume(take);
                return Ok(LineRead::SkippedTooLong);
            }
            out.extend_from_slice(&buf[..pos]);
            reader.consume(take);
            return Ok(LineRead::Line);
        }
        let len = buf.len();
        if skipping || total + len > MAX_LINE_BYTES {
            skipping = true;
            out.clear();
        } else {
            out.extend_from_slice(buf);
            total += len;
        }
        reader.consume(len);
    }
}

#[cfg(test)]
#[path = "../../tests/claude/history.rs"]
mod tests;
