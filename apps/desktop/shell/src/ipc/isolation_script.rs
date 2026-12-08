fn _render_isolation_script(commands: &[&str]) -> String {
    let mut sorted = commands.to_vec();
    sorted.sort_unstable();
    let entries = sorted
        .into_iter()
        .map(|name| format!("  '{name}',"))
        .collect::<Vec<_>>()
        .join("\n");
    let template = r#"const allowedCommands = new Set([
__ENTRIES__
])

window.__TAURI_ISOLATION_HOOK__ = (message) => {
  // The IPC transport fetches large Channel payloads using this internal command with a null
  // body. Blocking it strands an ordered Channel behind its first large message.
  // Keep this exact exception; do not broadly allow plugin commands.
  if (message?.cmd === 'plugin:__TAURI_CHANNEL__|fetch' && message.payload === null) {
    return message
  }
  // The Rust capability restricts this to the launcher and web/email URLs.
  // Do not admit filesystem opening or selection of an arbitrary executable.
  if (message?.cmd === 'plugin:opener|open_url') {
    const payload = message.payload
    if (!payload || typeof payload.url !== 'string' || payload.with != null
      || !/^(https?:|mailto:)/i.test(payload.url)) {
      throw new Error('Blocked malformed URL opener payload')
    }
    return message
  }
  if (!message || typeof message !== 'object' || !allowedCommands.has(message.cmd)) {
    throw new Error('Blocked IPC command')
  }
  if (!message.payload || typeof message.payload !== 'object') {
    throw new Error('Blocked malformed IPC payload')
  }
  return message
}
"#;
    template.replace("__ENTRIES__", &entries)
}
