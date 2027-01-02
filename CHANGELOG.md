## [0.1.2] - 2027-01-03

### Changed

- Closing first-launch setup before clicking Get started now exits Nanika without creating configuration, log, cache, or WebView files on macOS or Windows.
- Refreshed Windows application, taskbar, and system tray icons with crisp multi-DPI rendering matched to the taskbar scale.

### Fixed

- Nanika no longer opens a blank console window on Windows.
- Shortcut conflicts, attachment errors, and window or search failures no longer expose internal technical details beneath localized messages.

## [0.1.1] - 2026-12-30

### Added

- Choose how to open Nanika on first launch. Accept the suggested shortcut, record your own, or clear it to use the menu bar or system tray.
- Search extension commands in Settings, choose which ones appear in the launcher, and turn confirmation prompts on or off for supported commands.

### Changed

- Nanika appears in the macOS Dock or Windows taskbar during setup. After setup closes, Nanika stays available from the menu bar or system tray.
- Updated English and Simplified Chinese labels and error messages across the launcher, Settings, and built-in extensions.

### Fixed

- Nanika now starts even when the system rejects the launcher shortcut. You can choose a different shortcut in Settings.
- Chat opens even if a saved proxy URL or CLI path is invalid. Chat ignores the invalid value and keeps the remaining settings.
- Applications and Scripts keep searching valid folders when a saved folder list contains invalid entries.
- The Advanced settings header stays in place when the customization count appears or disappears.
