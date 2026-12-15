extension-name = Applications
setting-application-builtin-macos-system-applications-title = System applications
setting-application-builtin-macos-system-applications-description = Search system application folders.
group-search-locations = Search locations
setting-application-builtin-macos-user-applications-title = User applications
setting-application-builtin-macos-user-applications-description = Search applications in your user folder.
setting-application-builtin-windows-packaged-title = Packaged applications
setting-application-builtin-windows-packaged-description = Search registered packaged applications available to your user.
setting-application-builtin-windows-system-programs-title = System Start Menu
setting-application-builtin-windows-system-programs-description = Search the shared Windows Start Menu.
setting-application-builtin-windows-scoop-global-title = Global Scoop shims
setting-application-builtin-windows-scoop-global-description = Search active shims from the machine-wide Scoop installation.
setting-application-builtin-windows-scoop-user-title = User Scoop shims
setting-application-builtin-windows-scoop-user-description = Search active shims from your Scoop installation.
setting-application-builtin-windows-user-programs-title = User Start Menu
setting-application-builtin-windows-user-programs-description = Search your Windows Start Menu.
setting-application-roots-title = Folders
setting-application-roots-description = Search these folders in addition to your system applications.

action-open = Open
action-reveal-shortcut = Open shortcut location
action-reveal-finder = Show in Finder
action-reveal-file = Open file location
action-reveal-target = Open target location
group-location = Location

candidate-kind = Application

progress-finding-sources = Finding application sources
progress-scanning-sources = Scanning application sources
progress-updating-index = Updating application index

error-apply-configuration = Could not apply application settings.
error-invalid-configuration = Invalid application settings. Fix the highlighted values.
error-refresh-catalog = Could not refresh the application catalog.

error-read-catalog = Could not read the application catalog.
error-action-unavailable = Application action unavailable. Search again.
error-invalid-host-response = Unexpected response from host. Check whether the action completed.
error-refresh-cancelled = Application scan cancelled.
error-unsupported-protocol = Applications does not support the requested extension protocol.
error-not-initialized = Applications has not initialized yet.
error-unsupported-message = Applications received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Application action cancelled before acceptance.
    [rejected] Host rejected the application action.
   *[failed] Application action failed.
    [unconfirmed] Application action outcome unconfirmed. Check the app or file manager before retrying.
    }
