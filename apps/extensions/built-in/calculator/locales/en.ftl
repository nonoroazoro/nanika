extension-name = Calculator

action-copy-result = Copy result

error-unsupported-protocol = Calculator does not support the requested extension protocol.
error-not-initialized = Calculator has not initialized yet.
error-cancelled = Calculation cancelled.
error-unknown-action = This result or action is no longer available. Calculate again.
error-unsupported-message = Calculator received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Copy cancelled before it started.
    [rejected] Nanika rejected the copy request.
   *[failed] Copy failed.
    [unconfirmed] Could not confirm whether the content was copied. Check the clipboard before trying again.
    }
