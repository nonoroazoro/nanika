settings-general = General
settings-launcher = Launcher
settings-open-launcher = Open launcher
settings-hide-on-blur = Hide when focus is lost
settings-appearance = Appearance
settings-theme = Theme
settings-theme-system = System
settings-theme-light = Light
settings-theme-dark = Dark
settings-language = Language
settings-language-system = Follow System
settings-startup = Startup
settings-launch-at-login = Launch at login
settings-launch-at-login-description = Start Nanika automatically on login.
settings-startup-approval = Turn on to allow Nanika in System Settings.
settings-startup-repair = Turn on to repair launch at login.
settings-about = About
tray-open = Open Nanika
tray-quit = Quit
settings-window-title = Nanika Settings
native-add-folder = Add folder
settings-enable-extension = Enable { $name }
settings-enable-extension-title = Enable extension
settings-advanced = Advanced
settings-advanced-customized = { $count } customized
settings-hint-label = { $title } details
settings-error-label = { $title } error
extension-menu-label = { $name } menu
localization-load-failed = Translations could not load.
action-retry = Try again

settings-progress-units = { $label }: { $completed } of { $total }
settings-progress-updating = Updating { $label }

error-configuration-save-failed = The change could not be saved and was not applied.
error-configuration-applied-not-saved = The change took effect but could not be saved.
error-configuration-unavailable = The extension is unavailable; the change was not saved.
error-configuration-unconfirmed-not-saved = The change could not be confirmed and was not saved.
error-configuration-saved-not-applied = The change was saved but could not be applied.
notification-dismiss = Dismiss notification

validation-unknown-setting = Unknown setting.
validation-whole-number = Enter a whole number.
validation-integer-minimum = Enter { $value } or more.
validation-integer-maximum = Enter { $value } or less.
validation-integer-multiple = Enter a multiple of { $value }.
validation-integer-limit = Choose a finite or unlimited integer limit.
validation-text-required = Enter text.
validation-text-bytes = Enter at most { $value } UTF-8 bytes.
validation-boolean-required = Choose on or off.
validation-array-required = Enter a list.
validation-array-length = Enter at most { $value } entries.
validation-object-required = Enter an object.
validation-entry = Entry { $index }
validation-field = { $field }: { $error }
settings-limit-finite-label = { $label }: Use limit { $value }
settings-limit-finite-title = Use a numeric limit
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
settings-search-empty = No settings found
settings-search-count = { $count ->
    [one] { $count } result
   *[other] { $count } results
    }
settings-extensions = Extensions
settings-about-description = A home for your apps, commands, and extensions.
settings-app-information = Application information
settings-version = Version
window-controls = Window controls
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close-settings = Close Settings
settings-folder-add = Add folder
settings-folder-remove = Remove folder
settings-shortcut-label = Open launcher shortcut
settings-shortcut-recording = Press keys…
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
search-empty-description = Try another query.
launcher-menu = Nanika menu
launcher-unavailable = Search is unavailable.
launcher-display-failed = Search could not be displayed.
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
view-items-load-failed = Items could not load.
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

error-operation-extension-unavailable = Extension unavailable. Reopen the view.
error-operation-cancelled = Request cancelled.
error-operation-extension-terminated = Extension stopped before replying. An accepted system action may still complete.
error-operation-extension-io = Communication with the extension failed. Reopen the view.
error-operation-extension-protocol = Extension returned an invalid response. Reopen the view.
error-operation-text-read-failed = Could not load more text.
error-operation-text-read-timeout = Loading more text timed out.
error-operation-text-source-changed = Text source changed. Wait for the view to refresh.
error-operation-invalid-text-read = Invalid text request. Reopen the view.
error-operation-session-unavailable = Window session unavailable. Reopen Nanika.
error-operation-runtime-unavailable = Nanika is not ready for this request yet.

error-operation-search-changed = Search results changed. Select a current result.
error-operation-action-unavailable = Action unavailable. Reopen the menu or view.
error-operation-operation-pending = Another operation is still running.
error-operation-invocation-failed = Action failed.
error-operation-navigation-failed = Could not open or close the view. An accepted action may still have completed. Reopen Nanika.
error-operation-view-operation-failed = View update failed.

error-operation-invocation-unconfirmed = Action outcome unconfirmed; it may have completed. Check the result before retrying.
error-operation-settings-navigation-unsupported = This extension tried to open a Launcher view from Settings. Run this action in Launcher instead.

error-operation-view-operation-unconfirmed = View operation unconfirmed; an accepted action may have completed. Reopen the view and check.
error-operation-view-changed = The view has changed. Reopen or use the current view.
error-operation-view-interaction-unavailable = Action unavailable in this view. Reopen the view.
error-operation-confirmation-changed = The view changed after confirmation. Confirm the current action again.
error-operation-navigation-depth-reached = Too many views open. Go back first.
error-operation-cleanup-failed = Releasing the new view also failed:

error-operation-configuration-unconfirmed = Configuration result not received.

error-operation-refresh-unconfirmed = Extension closed without confirming the catalog refresh.
error-operation-host-services-unavailable = System service unavailable. Some extension features may not work.
error-operation-extension-storage-unavailable = Could not load extension records.
error-operation-extension-package-unavailable = Could not load extension package.
error-operation-extension-icon-unavailable = Could not load extension icon.
error-operation-extension-configuration-unavailable = Could not load extension settings.

error-operation-extension-exited = Extension stopped unexpectedly.
error-operation-extension-stop-unconfirmed = Extension exited without confirming stop completion.
error-operation-extension-still-stopping = Previous instance is still stopping. Wait before re-enabling.
error-operation-extension-registry-save-failed = Could not save the enabled state. Previous setting kept.
error-operation-extension-lifecycle-unconfirmed = Extension operation ended unconfirmed. Check its current state.
error-operation-extension-lifecycle-failed = Could not change extension enabled state.
error-operation-catalog-retirement-failed = Could not withdraw extension search results.
error-operation-application-shutting-down = Nanika is shutting down.
error-lifecycle-restarting = Extension failed. Restarting automatically…
error-lifecycle-stopping = Restarted extension failed. Stopping…
error-lifecycle-restart-failed = Automatic restart failed. Disable and re-enable the extension.
error-lifecycle-restart-limit = Extension failed again after restart. Disable and re-enable to retry.
error-lifecycle-recovery-stopped = Extension recovery stopped. See failures below.
error-lifecycle-original = Original failure
error-lifecycle-restarted = Restart failure
error-lifecycle-stop = Recovery failure

error-configuration-rejected = Change rejected; not saved or applied.
error-configuration-unconfirmed = Could not confirm whether the change was saved or applied. Check current settings.
error-operation-configuration-changed = Settings changed. Reopen the menu.
error-operation-configuration-property-unavailable = Setting unavailable here.
error-operation-invalid-configuration = Invalid value. Check the field requirements.
error-operation-configuration-submission-failed = Could not start settings update.

error-operation-runtime-startup-failed = Nanika could not start.
error-operation-built-in-inventory-unavailable = Could not load built-in extensions.
error-operation-host-configuration-unavailable = Could not open configuration.
error-operation-extension-registry-unavailable = Could not read extension registry.
error-operation-host-storage-unavailable = Could not open or update database.
error-operation-search-unavailable = Could not start search.
error-operation-startup-diagnostic-unavailable = Startup diagnostics unavailable.
launcher-startup-recovery = Resolve the issue below, then restart Nanika.
launcher-show-diagnostics = Show diagnostics
launcher-hide-diagnostics = Hide diagnostics
launcher-loading-diagnostics = Loading diagnostics…
launcher-diagnostics = Startup diagnostics
launcher-no-diagnostics = No additional diagnostics recorded.
error-operation-invalid-search-request = Invalid search request. Edit the query.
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
error-operation-invalid-host-preferences = Invalid launcher preferences.
error-operation-invalid-shortcut = Invalid shortcut. Record a different key combination.
error-operation-shortcut-registration-failed = Shortcut unavailable. It may be used by another app.
error-operation-shortcut-release-failed = Could not release the previous shortcut. Check current shortcuts.
error-operation-shortcut-cleanup-failed = Could not release the new shortcut during recovery; it may still be active.
error-operation-preferences-save-failed = Could not save preferences. Check current settings.
error-operation-preferences-rollback-failed = Could not restore previous preferences; saved and active values may differ.
error-operation-preferences-confirmation-failed = Could not confirm saved preferences. Check current settings.
error-operation-preferences-unconfirmed = Could not confirm preference change. Check current settings.
error-operation-native-language-update-failed = Preferences saved, but native language update failed. Retry the language setting.
error-operation-language-update-failed = Could not update language.
error-operation-directory-setting-unavailable = This setting no longer accepts folders. Reopen settings.
error-operation-directory-picker-failed = Folder picker failed.
error-operation-directory-unavailable = Selected folder unavailable. Choose another folder.
error-operation-directory-path-invalid = Unsupported folder path. Choose another folder.
error-operation-shortcut-recording-failed = Could not update shortcut recording.
error-operation-session-open-failed = Could not open launcher session. Reopen Nanika.
error-operation-search-acknowledgement-failed = Could not acknowledge search updates. Reopen Nanika.
error-operation-invalid-result-range = Invalid result range. Reopen Nanika.
error-operation-localization-busy = Too many translations loading. Wait a moment.
error-operation-localization-scope-invalid = Invalid translation request. Reopen the extension.
error-operation-localization-resources-unavailable = No translations available. Check the extension package.
error-operation-localization-package-changed = Translations belong to a different package. Reopen the extension.
error-operation-localization-instance-retired = Translation instance ended. Reopen the extension.
conversation-edit-title = Rename conversation
conversation-empty-title = Start a conversation
conversation-role-user = You
conversation-role-assistant = Assistant
conversation-role-tool = Tool
conversation-role-system = System
conversation-newline = New line

conversation-latest = Latest messages

quit-work-title = Quit while tasks are running?
quit-work-description = Tasks are still running. Keep running to let them finish, or stop and quit. Completed changes remain.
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

conversation-newer-questions = Newer questions
conversation-older-questions = Older questions
conversation-commands = Commands
