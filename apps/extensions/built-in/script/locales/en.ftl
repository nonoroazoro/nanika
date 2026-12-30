extension-name = Scripts
setting-script-roots-title = Folders
setting-script-roots-description = Find PowerShell, Python, JavaScript, and shell scripts in these folders.
group-search-locations = Search locations

action-run = Run

error-apply-configuration = Could not apply script settings.

error-read-catalog = Could not read the script list.
error-script-unavailable = Script unavailable. Check the script file.
error-invalid-host-response = Could not confirm whether the script ran. Check before running it again.
error-discovery = Could not scan for scripts. Check the folders in Scripts settings.
error-unsupported-protocol = Scripts does not support the requested extension protocol.
error-not-initialized = Scripts has not initialized yet.
error-unsupported-message = Scripts received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Script action cancelled before it started.
    [rejected] Nanika rejected the script action.
   *[failed] Script action failed.
    [unconfirmed] Could not confirm whether the script launched. Check before running again.
    }
