extension-name = Clipboard History
error-text-read = Could not load clipboard text.
setting-clipboard-syntax-highlighting-title = Syntax highlighting
setting-clipboard-syntax-highlighting-description = Color recognized code and Markdown in text previews.
group-appearance = Appearance
setting-clipboard-max-entries-title = Maximum history entries
setting-clipboard-max-entries-description = Maximum number of clipboard history entries kept locally.
group-history-retention = History retention
setting-clipboard-max-age-days-title = Maximum age in days
setting-clipboard-max-age-days-description = Maximum days clipboard history is kept locally.
group-danger-zone = Danger zone
setting-clipboard-clear-description = Permanently delete all clipboard history. Cannot be undone.
setting-clipboard-clear-button-label = Clear

action-copy = Copy to Clipboard
action-clipboard-clear-title = Clear history
action-clipboard-clear-confirmation-title = Clear all history?
action-clipboard-clear-confirmation-description = All clipboard history will be permanently deleted. Cannot be undone.

view-history-description = Search and copy clipboard history.
category-clipboard = Clipboard
keyword-clipboard = clipboard
keyword-history = history
keyword-paste = paste

view-search-placeholder = Search clipboard history
view-empty-title = No clipboard history
view-empty-description = Copied content will appear here.
view-empty-filtered-title = No matching entries
view-empty-filtered-description = Try a different search or filter.
filter-all = All Types
content-text = Text
content-files = Files
content-images = Images
content-image = Image
metadata-content-type = Content type
metadata-size = Size

entry-image = Image { $width } × { $height }
entry-files = { $name } and { $remaining } more

error-clear-history = Could not clear clipboard history.
error-action-unavailable = Clipboard action unavailable. Reopen Clipboard History.
error-open-history = Could not open Clipboard History.

error-update-history = Could not update Clipboard History; current view kept.
error-close-history = Could not close Clipboard History.
error-history-changed = Clipboard History changed. Reopen it.
error-history-interaction = Action unavailable in Clipboard History. Reopen it.
error-copied-monitor-failed = Copied, but clipboard tracking failed. Check the clipboard.

error-apply-configuration = Could not apply Clipboard History settings.
error-invalid-configuration = Invalid Clipboard History settings. Fix the highlighted values.

error-unsupported-protocol = Clipboard History does not support the requested extension protocol.
error-not-initialized = Clipboard History has not initialized yet.
error-unsupported-message = Clipboard History received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Copy cancelled before acceptance.
    [rejected] Host rejected the copy request.
   *[failed] Copy failed.
    [unconfirmed] Copy outcome unconfirmed. Check the clipboard before retrying.
    }
