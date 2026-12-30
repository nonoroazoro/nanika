import { readonly, writable } from "svelte/store";

import type { ConfirmationOutcome } from "../types/ConfirmationOutcome";
import type { ConfirmationRequest } from "../types/ConfirmationRequest";

const request = writable<ConfirmationRequest | null>(null);
let resolve: ((outcome: ConfirmationOutcome) => void) | null = null;
let decision: ConfirmationOutcome | null = null;
export const confirmation = readonly(request);

/**
 * Request the shared modal. Concurrent activations never replace a reviewed target.
 * Callers retain and revalidate their invocation authority after this resolves.
 * @param details The question, consequences, action label, optional icon, and optional skip checkbox.
 */
export async function confirmAction(details: ConfirmationRequest): Promise<ConfirmationOutcome>
{
    if (resolve)
    {
        return Promise.resolve({ confirmed: false, skipFutureConfirmation: false });
    }
    return new Promise<ConfirmationOutcome>(complete =>
    {
        resolve = complete;
        request.set(details);
    });
}

/**
 * Keep application-level keyboard shortcuts outside the modal's focus scope.
 */
export function confirmationPending(): boolean
{
    return resolve !== null;
}

/**
 * Record the first decision and close the modal before releasing its caller.
 * The returned callback belongs to this request's completed exit only.
 * @param confirmed Whether the user accepted the displayed operation.
 * @param skipFutureConfirmation Whether the user opted out of future confirmations (ignored on cancel).
 */
export function closeConfirmation(
    confirmed: boolean,
    skipFutureConfirmation = false
): (() => void) | null
{
    if (!resolve || decision !== null)
    {
        return null;
    }
    const outcome: ConfirmationOutcome = {
        confirmed,
        skipFutureConfirmation: confirmed && skipFutureConfirmation
    };
    decision = outcome;
    const current = resolve;
    request.set(null);
    return () =>
    {
        if (resolve === current)
        {
            _settle(outcome);
        }
    };
}

/**
 * Release an interrupted modal on unmount or window deactivation.
 * Preserve a recorded decision; an unanswered request is cancelled.
 */
export function interruptConfirmation(): void
{
    _settle(decision ?? { confirmed: false, skipFutureConfirmation: false });
}

function _settle(outcome: ConfirmationOutcome): void
{
    const complete = resolve;
    resolve = null;
    decision = null;
    request.set(null);
    complete?.(outcome);
}
