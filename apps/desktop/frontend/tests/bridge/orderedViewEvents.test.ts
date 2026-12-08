import assert from "node:assert/strict";
import { test } from "vitest";

import { orderedViewEvents } from "../../src/bridge/orderedViewEvents.ts";
import { operationFailure } from "../../src/localization/operation-errors.ts";

import type { ContextMenuRequest } from "../../src/generated/ContextMenuRequest.ts";
import type { ViewEventReceipt } from "../../src/generated/ViewEventReceipt.ts";
import type { ViewInteraction } from "../../src/types/ViewInteraction.ts";
import type { ViewInteractionRequest } from "../../src/types/ViewInteractionRequest.ts";

test("selection stays ordered before a captured action and only unsent selections coalesce", async () =>
{
    const sent: ViewInteraction[] = [];
    const { promise: first, resolve: finish } = Promise.withResolvers<undefined>();
    const enqueue = orderedViewEvents(async value =>
    {
        assert.ok(value.operation.kind === "event");
        sent.push(value.operation.event);
        if (sent.length === 1)
        {
            await first;
        }
        return { viewRevision: sent.length + 1, navigationRevision: sent.length * 2 };
    }, async () =>
    {
        throw new Error("Unexpected menu invocation");
    }).event;
    const two = enqueue(_request({ kind: "selectionChanged", collection_id: "collection", index: 1 }));
    const three = enqueue(_request({ kind: "selectionChanged", collection_id: "collection", index: 2 }));
    const four = enqueue(_request({ kind: "selectionChanged", collection_id: "collection", index: 3 }));
    const action = enqueue(
        _request({ kind: "actionInvoked", invocation: "default", item_id: "four", action_id: "open" })
    );
    const five = enqueue(_request({ kind: "selectionChanged", collection_id: "collection", index: 4 }));
    assert.equal(await three, null);
    assert.deepEqual(sent, [{ kind: "selectionChanged", collection_id: "collection", index: 1 }]);
    finish(undefined);
    await Promise.all([two, four, action, five]);
    assert.deepEqual(sent, [
        { kind: "selectionChanged", collection_id: "collection", index: 1 },
        { kind: "selectionChanged", collection_id: "collection", index: 3 },
        { kind: "actionInvoked", invocation: "default", item_id: "four", action_id: "open" },
        { kind: "selectionChanged", collection_id: "collection", index: 4 }
    ]);
});

test("a failed request retains its cause and does not lose an accepted following action", async () =>
{
    const cause = new Error("extension rejected selection");
    const sent: ViewInteractionRequest[] = [];
    const enqueue = orderedViewEvents(async value =>
    {
        sent.push(value);
        if (sent.length === 1)
        {
            throw cause;
        }
        return { viewRevision: 3, navigationRevision: 4 };
    }, async () =>
    {
        throw new Error("Unexpected menu invocation");
    }).event;
    const selection = enqueue(_request({ kind: "selectionChanged", collection_id: "collection", index: 1 }));
    const action = enqueue(
        _request({ kind: "actionInvoked", invocation: "default", item_id: "two", action_id: "open" })
    );
    await assert.rejects(selection, error => error === cause);
    assert.deepEqual(await action, { viewRevision: 3, navigationRevision: 4 });
    assert.equal(sent.length, 2);
});

test("menu actions share FIFO order, preserve their snapshot and return completion receipts", async () =>
{
    const sent: string[] = [];
    const first = Promise.withResolvers<undefined>();
    const menu = Promise.withResolvers<ViewEventReceipt>();
    const request: ContextMenuRequest = {
        sessionId: 1,
        target: { kind: "view", routeId: 1, revision: 1, itemId: "two" }
    };
    const queue = orderedViewEvents(async value =>
    {
        assert.ok(value.operation.kind === "event");
        sent.push(value.operation.event.kind);
        if (sent.length === 1)
        {
            await first.promise;
        }
        return { viewRevision: 2, navigationRevision: 3 };
    }, async (value, actionId, confirmed) =>
    {
        assert.deepEqual(value, request);
        assert.equal(actionId, "copy");
        assert.equal(confirmed, true);
        sent.push("menu");
        return menu.promise;
    });
    const selection = queue.event(_request({ kind: "selectionChanged", collection_id: "collection", index: 1 }));
    const action = queue.menu(request, "copy", true);
    const after = queue.event(_request({ kind: "selectionChanged", collection_id: "collection", index: 2 }));
    assert.deepEqual(sent, ["selectionChanged"]);
    first.resolve(undefined);
    await selection;
    assert.deepEqual(sent, ["selectionChanged", "menu"]);
    menu.resolve({ viewRevision: 2, navigationRevision: 5 });
    assert.deepEqual(await action, { viewRevision: 2, navigationRevision: 5 });
    await after;
    assert.deepEqual(sent, ["selectionChanged", "menu", "selectionChanged"]);
});

test("overflow rejects only the new request and preserves all accepted action barriers", async () =>
{
    const first = Promise.withResolvers<undefined>();
    let count = 0;
    const queue = orderedViewEvents(async () =>
    {
        count++;
        if (count === 1)
        {
            await first.promise;
        }
        return { viewRevision: count, navigationRevision: count * 2 };
    }, async () =>
    {
        throw new Error("Unexpected menu invocation");
    });
    const accepted = Array.from({ length: 17 }, async () =>
        queue.event(_request({
            kind: "actionInvoked",
            invocation: "default",
            item_id: "two",
            action_id: "copy"
        })));
    await assert.rejects(
        queue.event(_request({ kind: "actionInvoked", invocation: "default", item_id: "two", action_id: "copy" })),
        error =>
        {
            assert.deepEqual(operationFailure(error, "viewOperationUnconfirmed"), {
                kind: "host",
                code: "operationPending"
            });
            return true;
        }
    );
    first.resolve(undefined);
    await Promise.all(accepted);
    assert.equal(count, 17);
});

test("back and priority events bypass blocked FIFO work and the normal queue cap", async () =>
{
    const blocked = Promise.withResolvers<undefined>();
    const sent: string[] = [];
    const queue = orderedViewEvents(async value =>
    {
        if (value.operation.kind === "back")
        {
            sent.push("back");
            return { viewRevision: 3, navigationRevision: 3 };
        }
        const actionId = value.operation.event.kind === "actionInvoked"
            ? value.operation.event.action_id
            : value.operation.event.kind;
        sent.push(actionId);
        if (sent.length === 1)
        {
            await blocked.promise;
        }
        return actionId === "stop"
            ? { viewRevision: 2, navigationRevision: 2 }
            : { viewRevision: sent.length, navigationRevision: sent.length };
    }, async () =>
    {
        throw new Error("Unexpected menu invocation");
    });
    const head = queue.event(_request({
        kind: "actionInvoked",
        invocation: "default",
        item_id: "1",
        action_id: "normal-0"
    }));
    const queued = Array.from({ length: 16 }, async (_, index) =>
        queue.event(_request({
            kind: "actionInvoked",
            invocation: "default",
            item_id: "1",
            action_id: `normal-${index + 1}`
        })));
    const priorityStop = queue.event(
        _request({ kind: "actionInvoked", invocation: "explicit", item_id: null, action_id: "stop" }),
        { priority: true }
    );
    const back = queue.event({ sessionId: 1, routeId: 1, revision: 1, operation: { kind: "back" } });
    assert.deepEqual(await priorityStop, { viewRevision: 2, navigationRevision: 2 });
    assert.deepEqual(await back, { viewRevision: 3, navigationRevision: 3 });
    assert.deepEqual(sent.slice(0, 3), ["normal-0", "stop", "back"]);
    blocked.resolve(undefined);
    await Promise.all([head, ...queued]);
});

function _request(event: ViewInteraction): ViewInteractionRequest
{
    return { sessionId: 1, routeId: 1, revision: 1, operation: { kind: "event", event } };
}
