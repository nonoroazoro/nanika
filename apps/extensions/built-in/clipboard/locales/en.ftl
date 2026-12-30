extension-name = Clipboard History
error-text-read = Could not load clipboard text.
setting-clipboard-syntax-highlighting-title = Syntax highlighting
setting-clipboard-syntax-highlighting-description = Highlight code and Markdown in text previews.
group-appearance = Appearance
setting-clipboard-max-entries-title = Maximum entries
setting-clipboard-max-entries-description = Limit how many entries are stored on this device.
group-history-retention = History retention
setting-clipboard-max-age-days-title = Maximum age (days)
setting-clipboard-max-age-days-description = Choose how many days to keep clipboard history on this device.
group-danger-zone = Delete history
setting-clipboard-clear-description = Permanently delete all clipboard history. This can’t be undone.
setting-clipboard-clear-button-label = Clear

action-copy = Copy to clipboard
action-clipboard-clear-title = Clear history
action-clipboard-clear-confirmation-title = Clear all clipboard history?
action-clipboard-clear-confirmation-description = This permanently deletes all clipboard history. You can’t undo this action.

view-history-description = Search and copy clipboard history.
category-clipboard = Clipboard
keyword-clipboard = clipboard
keyword-history = history
keyword-paste = paste

view-search-placeholder = Search clipboard history
view-empty-title = No clipboard history
view-empty-description = Copied content will appear here.
view-empty-filtered-title = No matching entries
view-empty-filtered-description = Try a different search term or filter.
filter-all = All types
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

error-update-history = Could not update Clipboard History. You’re still seeing the previous results.
error-close-history = Could not close Clipboard History.
error-history-changed = Clipboard History changed. Reopen it.
error-history-interaction = Action unavailable in Clipboard History. Reopen it.
error-copied-monitor-failed = Copied, but Nanika couldn’t track the change. Check the clipboard.

error-apply-configuration = Could not apply Clipboard History settings.

error-unsupported-protocol = Clipboard History does not support the requested extension protocol.
error-not-initialized = Clipboard History has not initialized yet.
error-unsupported-message = Clipboard History received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Copy cancelled before it started.
    [rejected] Nanika rejected the copy request.
   *[failed] Copy failed.
    [unconfirmed] Could not confirm whether the content was copied. Check the clipboard before trying again.
    }
