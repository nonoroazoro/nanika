const allowedCommands = new Set([
  'acknowledge_search',
  'close_session',
  'dismiss_launcher',
  'read_context_menu',
  'read_keyboard_layout',
  'pick_composer_files',
  'read_configuration_menu',
  'invoke_configuration_menu',
  'invoke_context_menu',
  'invoke_candidate',
  'open_session',
  'publish_query',
  'read_results',
  'read_text',
  'read_localization_resources',
  'read_startup_diagnostic',
  'view_event',
  'open_settings',
  'read_settings',
  'search_settings',
  'acknowledge_settings_delivery',
  'settings_ready',
  'settings_window_action',
  'save_settings',
  'invoke_settings_action',
  'set_extension_enabled',
  'pick_settings_directory',
  'save_host_settings',
  'set_shortcut_recording',
  'read_startup',
  'set_startup',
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
