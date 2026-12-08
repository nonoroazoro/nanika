import type { ContextMenuRequest } from "../generated/ContextMenuRequest.ts";
import type { OperationError } from "../generated/OperationError.ts";
import type { ViewEventReceipt } from "../generated/ViewEventReceipt.ts";
import type { ViewInteractionRequest } from "../types/ViewInteractionRequest.ts";

// A selection is replaceable only before dispatch and before a following action.
// The action keeps its captured item id and never overtakes earlier input.
// Stop/Back/Cancel priority requests bypass the normal FIFO queue.
export function orderedViewEvents(
    send: (request: ViewInteractionRequest) => Promise<ViewEventReceipt>,
    sendMenu: (request: ContextMenuRequest, actionId: string, confirmed: boolean) => Promise<ViewEventReceipt | null>
)
{
    interface Pending
    {
        request: ViewInteractionRequest | null;
        dispatch: () => Promise<ViewEventReceipt | null>;
        resolve: (receipt: ViewEventReceipt | null) => void;
        reject: (error: unknown) => void;
    }
    const pending: Pending[] = [];
    let running = false;

    return {
        event: async (
            request: ViewInteractionRequest,
            options?: { priority?: boolean; }
        ): Promise<ViewEventReceipt | null> =>
        {
            if (options?.priority === true || request.operation.kind === "back")
            {
                return await send(request);
            }
            return _enqueue(request, async () => send(request));
        },
        // A menu is an action barrier. Its frozen snapshot is never coalesced or rebased.
        menu: async (request: ContextMenuRequest, actionId: string, confirmed: boolean) =>
            _enqueue(null, async () => sendMenu(request, actionId, confirmed))
    };

    async function _enqueue(
        request: ViewInteractionRequest | null,
        dispatch: () => Promise<ViewEventReceipt | null>
    ): Promise<ViewEventReceipt | null>
    {
        return new Promise((resolve, reject) =>
        {
            const previous = pending.at(-1);
            if (
                request?.operation.kind === "event" && request.operation.event.kind === "selectionChanged"
                && previous?.request?.operation.kind === "event"
                && previous.request.operation.event.kind === "selectionChanged"
                && previous.request.sessionId === request.sessionId && previous.request.routeId === request.routeId
            )
            {
                pending.pop();
                previous.resolve(null);
            }
            if (pending.length >= 16)
            {
                reject(Object.assign(
                    new Error("View input is pending. Wait for the extension before continuing."),
                    {
                        kind: "host",
                        code: "operationPending"
                    } satisfies OperationError
                ));
                return;
            }
            pending.push({ request, dispatch, resolve, reject });
            void _drain();
        });
    }

    async function _drain(): Promise<void>
    {
        if (running)
        {
            return;
        }
        running = true;
        try
        {
            while (pending.length)
            {
                const next = pending.shift();
                if (!next)
                {
                    break;
                }
                try
                {
                    next.resolve(await next.dispatch());
                }
                catch (error)
                {
                    next.reject(error);
                }
            }
        }
        finally
        {
            running = false;
        }
    }
}
