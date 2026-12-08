import assert from "node:assert/strict";
import { expect, test } from "vitest";

import { ConversationDraftStore } from "../../src/bridge/ConversationDraftStore";
import { conversationView } from "../fixtures/conversation";

const authority = { routeId: 1, binding: "session-binding", nextSubmission: 1, consumedPermissions: [] };

test("covered routes retain drafts and pending submissions through remount and acknowledgement", () =>
{
    const store = new ConversationDraftStore();
    const draft = store.controls(1, conversationView).get("composer");
    assert.ok(draft);
    draft.edit("Keep my draft 中文");
    draft.submit(conversationView, authority);
    store.retain([1, 2]);
    const remounted = store.controls(1, conversationView).get("composer");
    assert.ok(remounted);
    expect(remounted).toBe(draft);
    expect(remounted.text).toBe("Keep my draft 中文");
    expect(remounted.submit(conversationView, authority)).toMatchObject({ submission_id: 2 });
    store.controls(1, {
        ...conversationView,
        operation: { submissionId: 2, state: { kind: "admitted" } }
    });
    expect(remounted.text).toBe("");
    expect(remounted.pending).toBe(false);
});

test("retired routes and new bindings cannot recover old draft or submission authority", () =>
{
    const store = new ConversationDraftStore();
    const original = store.controls(1, conversationView).get("composer");
    assert.ok(original);
    original.edit("old draft");
    const next = { ...conversationView, binding: "new-session" };
    const replacement = store.controls(1, next).get("composer");
    assert.ok(replacement);
    expect(replacement).not.toBe(original);
    expect(replacement.text).toBe("");
    expect(original.submit(next, { ...authority, binding: next.binding })).toBeNull();
    replacement.edit("new draft");
    store.retain([]);
    const reopened = store.controls(1, next).get("composer");
    assert.ok(reopened);
    expect(reopened).not.toBe(replacement);
    expect(reopened.text).toBe("");
});

test("only controls still published for a live conversation retain their text", () =>
{
    const store = new ConversationDraftStore();
    const withRename = {
        ...conversationView,
        rename: { id: "rename", actionId: "rename", placeholder: "Title", maxChars: 256 }
    };
    const draft = store.controls(1, withRename).get("rename");
    assert.ok(draft);
    draft.edit("Unsent title");
    expect(store.controls(1, withRename).get("rename")?.text).toBe("Unsent title");
    expect(store.controls(1, conversationView).has("rename")).toBe(false);
    expect(store.controls(1, withRename).get("rename")?.text).toBe("");
});

test("switching bindings on one route preserves drafts in a bounded LRU and retires with route", () =>
{
    const store = new ConversationDraftStore();
    const draftA = store.controls(1, { ...conversationView, binding: "binding-a" }).get("composer");
    assert.ok(draftA);
    draftA.edit("Unsent in session A");

    const draftB = store.controls(1, { ...conversationView, binding: "binding-b" }).get("composer");
    assert.ok(draftB);
    draftB.edit("Unsent in session B");

    expect(store.controls(1, { ...conversationView, binding: "binding-a" }).get("composer")).toBe(draftA);
    expect(draftA.text).toBe("Unsent in session A");
    expect(store.controls(1, { ...conversationView, binding: "binding-b" }).get("composer")).toBe(draftB);
    expect(draftB.text).toBe("Unsent in session B");

    // Touching bindings up to the LRU bound keeps recent bindings and evicts the oldest unused one.
    for (let index = 0; index < 15; index++)
    {
        store.controls(1, { ...conversationView, binding: `binding-extra-${index}` });
    }
    const evictedA = store.controls(1, { ...conversationView, binding: "binding-a" }).get("composer");
    expect(evictedA).not.toBe(draftA);
    expect(evictedA?.text).toBe("");

    store.retain([]);
    const clearedB = store.controls(1, { ...conversationView, binding: "binding-b" }).get("composer");
    expect(clearedB).not.toBe(draftB);
    expect(clearedB?.text).toBe("");
});
