settings-general = General
settings-launcher = Launcher
settings-open-launcher = Open launcher
settings-hide-on-blur = Hide when focus is lost
settings-appearance = Appearance
settings-theme = Theme
settings-theme-system = Follow System
settings-theme-light = Light
settings-theme-dark = Dark
settings-language = Language
settings-language-system = Follow System
settings-startup = Startup
settings-launch-at-login = Launch at login
settings-launch-at-login-description = Start Nanika automatically on login.
settings-startup-approval = Turn this on, then allow Nanika to open at login in System Settings.
settings-startup-repair = Turn this on to restore automatic startup at login.
settings-about = About
tray-open = Open Nanika
tray-quit = Quit
settings-window-title = Nanika Settings
native-add-folder = Add folder
settings-enable-extension = Enable { $name }
settings-enable-extension-title = Enable extension
settings-commands = Commands
settings-commands-filter = Filter commands…
settings-commands-filter-label = Filter commands
settings-commands-filter-clear = Clear filter
settings-commands-empty = No matching commands
settings-commands-enabled-count = { $enabled } / { $total }
settings-command-show-label = Show { $name } in launcher
settings-command-show-hint = Show in launcher
settings-command-confirm = Confirm first
settings-command-confirm-label = Ask before running { $name }
settings-command-confirm-hint = Ask before running this command
confirmation-dont-ask-again = Don't ask again
settings-advanced = Advanced
settings-advanced-customized = { $count } customized
settings-hint-label = { $title } details
settings-error-label = { $title } error
extension-menu-label = { $name } menu
localization-load-failed = Could not load translations.
action-retry = Try again

settings-progress-units = { $label }: { $completed } of { $total }
settings-progress-updating = Updating { $label }

error-configuration-save-failed = Could not save this change. It hasn’t taken effect.
error-configuration-applied-not-saved = This change took effect but couldn’t be saved.
error-configuration-unavailable = The extension is unavailable. Your change wasn’t saved.
error-configuration-unconfirmed-not-saved = Your change wasn’t saved. Check whether it took effect.
error-configuration-saved-not-applied = Your change was saved but didn’t take effect.
notification-dismiss = Dismiss notification

validation-unknown-setting = Unknown setting.
validation-whole-number = Enter a whole number.
validation-integer-minimum = Enter { $value } or more.
validation-integer-maximum = Enter { $value } or less.
validation-integer-multiple = Enter a multiple of { $value }.
validation-integer-limit = Enter a limit or choose Unlimited.
validation-text-required = Enter text.
validation-text-bytes = Enter at most { $value } UTF-8 bytes.
validation-boolean-required = Choose on or off.
validation-array-required = Enter a list.
validation-array-length = Enter at most { $value } entries.
validation-object-required = Enter an object.
validation-entry = Entry { $index }
validation-field = { $field }: { $error }
settings-limit-finite-label = { $label }: Use limit { $value }
settings-limit-finite-title = Set a limit
settings-limit-unlimited-label = { $label }: Unlimited
settings-limit-unlimited-title = Unlimited
settings-array-entry-label = { $label }, entry { $index }
settings-array-remove-label = Remove { $label } entry { $index }
settings-array-remove = Remove
settings-array-add = Add entry
settings-array-show-more = Show more ({ $count })
settings-array-count = { $count } / { $maximum }
settings-object-include = Include
settings-object-include-label = Include { $field }
settings-object-field-label = { $label }, { $field }

settings-title = Settings
settings-navigation = Settings navigation
settings-content = Settings content
settings-loading = Loading settings…
settings-search = Search settings
settings-search-placeholder = Search
settings-search-clear = Clear search
settings-search-results = Settings search results
settings-sections = Settings sections
settings-search-empty = No matching settings
settings-search-count = { $count ->
    [one] { $count } result
   *[other] { $count } results
    }
settings-extensions = Extensions
settings-about-description = Manage your apps, commands, and extensions.
settings-app-information = Application information
settings-version = Version
window-controls = Window controls
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close-settings = Close Settings
settings-folder-add = Add folder
settings-folder-remove = Remove folder
settings-shortcut-setup = Open Nanika from anywhere
settings-shortcut-instructions = Use the suggested shortcut or click above to record your own.
settings-shortcut-selected = Select “Get started” to use this shortcut to open Nanika.
settings-shortcut-conflict = Try another shortcut or clear it to continue.
settings-shortcut-start = Get started
settings-shortcut-clear = Clear shortcut
settings-shortcut-restore = Restore shortcut
settings-shortcut-empty = No shortcut
settings-shortcut-tray = { $platform ->
    [macos] Click the Nanika icon in the menu bar to open the launcher.
   *[windows] Click the Nanika icon in the system tray to open the launcher.
    }
settings-shortcut-label = Open launcher shortcut
settings-shortcut-recording = Press a new shortcut…
settings-shortcut-recording-hint = Press the keys together. Press Esc to cancel.
settings-shortcut-modifiers = { $platform ->
    [macos] Use Control, Option, or Command with a key.
   *[windows] Use Ctrl, Alt, or the Windows key with another key.
    }
extension-state = { $state ->
    [disabled] Disabled
    [dormant] Ready on demand
    [starting] Starting…
    [ready] Running
    [stopping] Stopping…
   *[failed] Unavailable
    }
launcher-label = Nanika launcher
launcher-search = Search for apps and commands
launcher-results = Results
launcher-searching = Searching extensions…
launcher-searching-count = { $count ->
    [one] Searching { $count } extension…
   *[other] Searching { $count } extensions…
    }
launcher-empty = No results
search-empty-description = Try a different search term.
launcher-menu = Nanika menu
launcher-unavailable = Search is unavailable.
launcher-display-failed = Could not show search results.
actions-label = Actions
action-cancel = Cancel
action-confirm = Confirm
view-label = Extension view
view-back = Back to previous view
view-search = Search this view
view-content-filter = Content filter
view-details = Details
view-items = Items
view-loading-items = Loading items…
view-items-load-failed = Could not load items.
view-text-content = Detail content
view-text-load-more = Load more text
view-files = Files
view-file-collection = File collection
view-file-collection-label = { $count ->
    [one] Collection of { $count } item
   *[other] Collection of { $count } items
    }
view-file-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
    }
view-file-paths = { $count ->
    [one] Path
   *[other] Paths
    }
view-files-more = { $count ->
    [one] { $count } more file
   *[other] { $count } more files
    }

error-operation-extension-unavailable = This extension is unavailable. Reopen it.
error-operation-cancelled = Request cancelled.
error-operation-extension-terminated = The extension stopped before responding. Check whether the system action finished before trying again.
error-operation-extension-io = Could not reach the extension. Reopen it.
error-operation-extension-protocol = The extension returned an invalid response. Reopen it.
error-operation-text-read-failed = Could not load more text.
error-operation-text-read-timeout = Loading more text timed out.
error-operation-text-source-changed = The text changed. Wait for the view to refresh.
error-operation-invalid-text-read = Invalid text request. Reopen the view.
error-operation-session-unavailable = This window is no longer available. Reopen Nanika.
error-operation-runtime-unavailable = Nanika isn’t ready yet. Try again in a moment.

error-operation-search-changed = Search results changed. Select a result again.
error-operation-action-unavailable = Action unavailable. Reopen the menu or view.
error-operation-operation-pending = Another operation is still running.
error-operation-invocation-failed = Action failed.
error-operation-navigation-failed = Could not open or close this view. Reopen Nanika and check whether the action finished.
error-operation-view-operation-failed = View update failed.

error-operation-invocation-unconfirmed = The action may have finished. Check the result before trying again.
error-operation-settings-navigation-unsupported = Run this action from the launcher instead of Settings.

error-operation-view-operation-unconfirmed = This action may have finished. Reopen the view and check before trying again.
error-operation-view-changed = This view changed. Try again here.
error-operation-view-interaction-unavailable = Action unavailable in this view. Reopen the view.
error-operation-confirmation-changed = The view changed. Review the action and confirm again.
error-operation-navigation-depth-reached = Too many views open. Go back first.
error-operation-cleanup-failed = Could not close the new view either.

error-operation-configuration-unconfirmed = Could not confirm the settings update.

error-operation-refresh-unconfirmed = The extension closed before confirming the list was refreshed.
error-operation-host-services-unavailable = A system service is unavailable. Some extension features may not work.
error-operation-extension-storage-unavailable = Could not load extension records.
error-operation-extension-package-unavailable = Could not load extension package.
error-operation-extension-icon-unavailable = Could not load extension icon.
error-operation-extension-configuration-unavailable = Could not load extension settings.

error-operation-extension-exited = Extension stopped unexpectedly.
error-operation-extension-stop-unconfirmed = The extension exited before confirming it had stopped.
error-operation-extension-still-stopping = The extension is still stopping. Wait a moment before enabling it again.
error-operation-extension-registry-save-failed = Could not save this change. The previous setting is still in effect.
error-operation-extension-lifecycle-unconfirmed = Could not confirm the result. Check the extension’s current status.
error-operation-extension-lifecycle-failed = Could not enable or disable this extension.
error-operation-catalog-retirement-failed = Could not remove this extension’s search results.
error-operation-application-shutting-down = Nanika is shutting down.
error-lifecycle-restarting = Extension failed. Restarting automatically…
error-lifecycle-stopping = Restarted extension failed. Stopping…
error-lifecycle-restart-failed = Automatic restart failed. Disable and re-enable the extension.
error-lifecycle-restart-limit = Extension failed again after restart. Disable and re-enable to retry.
error-lifecycle-recovery-stopped = Automatic recovery stopped. See the details below.
error-lifecycle-original = Original failure
error-lifecycle-restarted = Restart failure
error-lifecycle-stop = Recovery failure

error-configuration-rejected = This change was rejected. It wasn’t saved and hasn’t taken effect.
error-configuration-unconfirmed = Check your settings. We couldn’t confirm whether the change was saved or took effect.
error-operation-configuration-changed = Settings changed. Reopen the menu.
error-operation-configuration-property-unavailable = Setting unavailable here.
error-operation-invalid-configuration = Check the format and try again.
error-operation-configuration-submission-failed = Could not update settings. Try again.

error-operation-runtime-startup-failed = Nanika could not start.
error-operation-built-in-inventory-unavailable = Could not load built-in extensions.
error-operation-host-configuration-unavailable = Could not open the settings file.
error-operation-extension-registry-unavailable = Could not read the list of extensions.
error-operation-host-storage-unavailable = Could not open or update database.
error-operation-search-unavailable = Could not start search.
error-operation-startup-diagnostic-unavailable = Startup diagnostics unavailable.
launcher-startup-recovery = Resolve the issue below, then restart Nanika.
launcher-show-diagnostics = Show diagnostics
launcher-hide-diagnostics = Hide diagnostics
launcher-loading-diagnostics = Loading diagnostics…
launcher-diagnostics = Startup diagnostics
launcher-no-diagnostics = No other details are available.
error-operation-invalid-search-request = Check your search term and try again.
error-operation-search-query-too-long = Search query too long.
error-operation-search-submission-failed = Could not update search.
error-operation-settings-search-failed = Could not search settings.
error-operation-settings-read-failed = Could not read settings.
error-operation-settings-open-failed = Could not open Settings.
error-operation-settings-ready-failed = Settings failed to update.
error-operation-window-drag-failed = Could not move window.
error-operation-window-minimize-failed = Could not minimize window.
error-operation-window-resize-failed = Could not resize window.
error-operation-window-close-failed = Could not hide window.
error-operation-startup-read-failed = Could not read launch-at-login status.
error-operation-startup-write-unconfirmed = Could not confirm launch-at-login change. Check its current status.
search-input-too-long = Up to { $maximum } characters supported.
error-operation-invalid-host-preferences = Check your launcher settings.
error-operation-invalid-shortcut = This shortcut isn’t valid. Try a different key combination.
error-operation-shortcut-registration-failed = Shortcut unavailable. Another app may be using it.
error-operation-shortcut-release-failed = The old shortcut may still work. Check your shortcut settings.
error-operation-shortcut-cleanup-failed = The new shortcut may still work. Check your shortcut settings.
error-operation-preferences-save-failed = Could not save settings. Check your current settings.
error-operation-preferences-rollback-failed = Could not restore your previous settings. Saved settings may differ from those in use.
error-operation-preferences-confirmation-failed = Could not confirm whether your settings were saved. Check your current settings.
error-operation-preferences-unconfirmed = Could not confirm the change. Check your current settings.
error-operation-native-language-update-failed = Settings saved, but the menu language didn’t update. Select the language again.
error-operation-language-update-failed = Could not update language.
error-operation-directory-setting-unavailable = This setting no longer accepts folders. Reopen Settings.
error-operation-directory-picker-failed = Could not open the folder picker.
error-operation-directory-unavailable = Selected folder unavailable. Choose another folder.
error-operation-directory-path-invalid = Unsupported folder path. Choose another folder.
error-operation-shortcut-recording-failed = Could not update shortcut recording. Try again.
error-operation-session-open-failed = Could not open the launcher. Reopen Nanika.
error-operation-search-acknowledgement-failed = Could not confirm the search update. Reopen Nanika.
error-operation-invalid-result-range = Could not display these results. Reopen Nanika.
error-operation-localization-busy = Translations are still loading. Try again in a moment.
error-operation-localization-scope-invalid = Invalid translation request. Reopen the extension.
error-operation-localization-resources-unavailable = No translations available. Check the extension package.
error-operation-localization-package-changed = Translations belong to a different package. Reopen the extension.
error-operation-localization-instance-retired = The extension closed while translations were loading. Reopen it.
conversation-edit-title = Rename conversation
conversation-empty-title = Start a conversation
conversation-role-user = You
conversation-role-assistant = Assistant
conversation-role-tool = Tool
conversation-role-system = System
conversation-newline = New line

conversation-latest = Jump to latest messages

quit-work-title = Quit while tasks are running?
quit-work-description = Keep Nanika running to let tasks finish, or stop them and quit. Completed changes will be kept.
quit-work-stop = Stop tasks and quit
quit-work-keep = Keep running

conversation-working-label = Working

conversation-technical-details = Error details
conversation-copy-diagnostic = Copy diagnostic information
conversation-diagnostic-copied = Copied

conversation-navigation = Questions in this conversation
conversation-filter-questions = Find
conversation-no-questions = No matching questions


conversation-image-unavailable = Image unavailable
conversation-code-copy = Copy
conversation-code-copied = Copied
conversation-code-copy-failed = Could not copy code.
conversation-link-open-failed = Could not open the link.

conversation-activity = Activity
conversation-worked-for = Worked for { $seconds }s

composer-attach-files = Attach files
error-operation-attachment-limit-exceeded = Attach up to 16 files at a time.
error-operation-attachment-not-file = Only files can be attached, not folders.
error-operation-attachment-symlink-unsupported = Symbolic links cannot be attached.
error-operation-attachment-too-large = Each attachment must be 64 MB or smaller.
error-operation-attachment-unavailable = Could not access the selected attachment.

conversation-newer-questions = Newer questions
conversation-older-questions = Older questions
conversation-commands = Commands
