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
  // The Rust capability restricts plugin:opener|open_url to the launcher and web/email URLs.
  // Local filesystem links route exclusively through open_local_file, which enforces safe Open vs Reveal policy in Rust.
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
  if (message.cmd === 'open_local_file') {
    const keys = Object.keys(message.payload)
    const request = message.payload.request
    if (
      keys.length !== 1
      || keys[0] !== 'request'
      || !request
      || typeof request !== 'object'
      || Array.isArray(request)
    ) {
      throw new Error('Blocked malformed local file payload')
    }
    const reqKeys = Object.keys(request)
    const sessionId = request.sessionId
    const target = request.target
    if (
      reqKeys.length !== 2
      || !reqKeys.includes('sessionId')
      || !reqKeys.includes('target')
      || typeof sessionId !== 'number'
      || !Number.isSafeInteger(sessionId)
      || sessionId <= 0
      || typeof target !== 'string'
      || target.length === 0
      || target.length > 4096
      // eslint-disable-next-line no-control-regex
      || /[\x00-\x1f\x7f]/.test(target)
    ) {
      throw new Error('Blocked malformed local file payload')
    }
  }
  return message
}
"#;
    template.replace("__ENTRIES__", &entries)
}
