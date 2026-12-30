extension-name = Applications
setting-application-builtin-macos-system-applications-title = System applications
setting-application-builtin-macos-system-applications-description = Search system application folders.
group-search-locations = Search locations
setting-application-builtin-macos-user-applications-title = User applications
setting-application-builtin-macos-user-applications-description = Search applications in your user folder.
setting-application-builtin-windows-packaged-title = Packaged applications
setting-application-builtin-windows-packaged-description = Search packaged apps registered for your account.
setting-application-builtin-windows-system-programs-title = System Start Menu
setting-application-builtin-windows-system-programs-description = Search the shared Windows Start Menu.
setting-application-builtin-windows-scoop-global-title = Global Scoop shims
setting-application-builtin-windows-scoop-global-description = Search Scoop shortcuts available to all users.
setting-application-builtin-windows-scoop-user-title = User Scoop shims
setting-application-builtin-windows-scoop-user-description = Search Scoop shortcuts installed for your account.
setting-application-builtin-windows-user-programs-title = User Start Menu
setting-application-builtin-windows-user-programs-description = Search your Windows Start Menu.
setting-application-roots-title = Folders
setting-application-roots-description = Also search these folders for applications.

action-open = Open
action-reveal-shortcut = Open shortcut location
action-reveal-finder = Show in Finder
action-reveal-file = Open file location
action-reveal-target = Open target location
group-location = Location

candidate-kind = Application

progress-finding-sources = Finding application folders…
progress-scanning-sources = Scanning for applications…
progress-updating-index = Updating the application index…

error-apply-configuration = Could not apply application settings.
error-refresh-catalog = Could not refresh the app list.

error-read-catalog = Could not read the app list.
error-action-unavailable = Application action unavailable. Search again.
error-invalid-host-response = Could not confirm the result. Check whether the action finished before trying again.
error-refresh-cancelled = Application scan cancelled.
error-unsupported-protocol = Applications does not support the requested extension protocol.
error-not-initialized = Applications has not initialized yet.
error-unsupported-message = Applications received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Application action cancelled before it started.
    [rejected] Nanika rejected the application action.
   *[failed] Application action failed.
    [unconfirmed] Application action outcome unconfirmed. Check the app or file manager before retrying.
    }
