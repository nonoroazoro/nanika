extension-name = Scripts
setting-script-roots-title = Folders
setting-script-roots-description = Find PowerShell, Python, JavaScript, and shell scripts in these folders.
group-search-locations = Search locations

action-run = Run

error-apply-configuration = Could not apply script settings.
error-invalid-configuration = Invalid script settings. Fix the highlighted values.

error-read-catalog = Could not read the script catalog.
error-script-unavailable = Script unavailable. Check the script file.
error-invalid-host-response = Unexpected response from host. Check whether the script ran.
error-discovery = Could not discover scripts. Check the configured folders.
error-unsupported-protocol = Scripts does not support the requested extension protocol.
error-not-initialized = Scripts has not initialized yet.
error-unsupported-message = Scripts received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Script action cancelled before acceptance.
    [rejected] Host rejected the script action.
   *[failed] Script action failed.
    [unconfirmed] Could not confirm whether the script launched. Check before running again.
    }
