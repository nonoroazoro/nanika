extension-name = Calculator

action-copy-result = Copy result

error-unsupported-protocol = Calculator does not support the requested extension protocol.
error-not-initialized = Calculator has not initialized yet.
error-cancelled = Calculation cancelled.
error-unknown-action = Result or action unavailable. Calculate the expression again.
error-unsupported-message = Calculator received an unsupported request.

error-host-service = { $outcome ->
    [cancelled] Copy cancelled before acceptance.
    [rejected] Host rejected the copy request.
   *[failed] Copy failed.
    [unconfirmed] Copy outcome unconfirmed. Check the clipboard before retrying.
    }
