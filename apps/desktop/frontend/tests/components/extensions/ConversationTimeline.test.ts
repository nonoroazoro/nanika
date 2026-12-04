import assert from "node:assert/strict";
import { expect, test } from "vitest";

import { conversationRows, groupConversationActivity } from "./full-projection-baseline";
import { ConversationTimeline } from "../../../src/components/extensions/ConversationTimeline.svelte";
import { richConversation } from "../../../verification/fixtures/conversation-rich";

import type { ConversationMessage } from "../../../src/generated/ConversationMessage";

const entries = (messages: ConversationMessage[]) =>
    messages.map((message, ordinal) => ({ ordinal, message, preview: message.id }));

test("incremental rows retain provider order, activity placement and stable untouched objects", () =>
{
    const [user, tool, search, answer] = structuredClone(richConversation.messages);
    assert.ok(user && tool && search && answer);
    const messages = [user, answer, tool, search];
    const timeline = new ConversationTimeline();
    let publications = 0;
    timeline.rows.subscribe(() =>
    {
        publications++;
    });
    timeline.apply({ reset: true, entries: entries(messages), count: messages.length });
    expect(publications).toBe(2);
    const expected = conversationRows(messages, groupConversationActivity(messages));
    expect(timeline.rows.slice(0, timeline.rows.length)).toEqual(expected);
    const untouched = timeline.rows.at(0);
    const activity = timeline.rows.at(1);
    const changed = { ...answer, document: { ...answer.document, revision: "2" } };
    timeline.apply({ reset: false, entries: [{ ordinal: 1, message: changed, preview: "" }], count: 4 });
    expect(timeline.rows.at(0)).toBe(untouched);
    expect(timeline.rows.at(1)).toBe(activity);
    expect(timeline.messages[1]).toBe(changed);
    expect(publications).toBe(3);
});

test("working begins before output and empty completed disclosures disappear", () =>
{
    const [user, , , answer] = structuredClone(richConversation.messages);
    assert.ok(user && answer);
    const timeline = new ConversationTimeline();
    timeline.setWorking(true);
    timeline.apply({ reset: true, entries: entries([user]), count: 1 });
    expect(timeline.rows.slice(0, 9).map(row => row.kind)).toEqual(["message", "activity"]);
    timeline.apply({ reset: false, entries: [{ ordinal: 1, message: answer, preview: "" }], count: 2 });
    expect(timeline.rows.slice(0, 9).map(row => row.kind)).toEqual(["message", "activity", "message"]);
    const liveAnswer = timeline.rows.at(2);
    expect(liveAnswer?.kind === "message" && liveAnswer.turnId).toBe(timeline.latest?.id);
    expect(answer.document.id).not.toBe(timeline.latest?.id);
    timeline.setWorking(false);
    expect(timeline.rows.slice(0, 9).map(row => row.kind)).toEqual(["message", "message"]);
});

test("steered messages and late activity retain their original native ordering", () =>
{
    const [user, tool, search, answer] = structuredClone(richConversation.messages);
    assert.ok(user?.details && tool && search && answer?.details);
    user.details.turnId = "rich-turn";
    answer.details.turnId = "rich-turn";
    const steer = { ...user, id: "steer", document: { ...user.document, id: "steer-doc" } };
    const next = {
        ...user,
        id: "next",
        document: { ...user.document, id: "next-doc" },
        details: { ...user.details, turnId: "next-turn" }
    };
    const messages = [user, answer, steer, tool, search, next];
    const timeline = new ConversationTimeline();
    for (const entry of entries(messages))
    {
        timeline.apply({ reset: false, entries: [entry], count: entry.ordinal + 1 });
    }
    const expected = conversationRows(messages, groupConversationActivity(messages)).filter(row =>
    {
        return row.kind === "message" || row.turn.activity.length;
    });
    expect(timeline.rows.slice(0, 99)).toEqual(expected);
    expect(timeline.anchors.map(anchor => anchor.id)).toEqual([user.id, steer.id, next.id]);
    expect(timeline.lastAssistant).toBe(answer.id);
});

test("empty reasoning creates no disclosure while diagnostics remain visible", () =>
{
    const [user, tool, , answer] = structuredClone(richConversation.messages);
    assert.ok(user && tool?.details && answer);
    tool.document.utf16Length = 0;
    delete tool.details.summary;
    tool.details.attachments = [];
    tool.details.turnDurationMs = 14321;
    const timeline = new ConversationTimeline();
    timeline.apply({ reset: true, entries: entries([user, tool, answer]), count: 3 });
    expect(timeline.latest?.durationMs).toBe(14321);
    expect(timeline.rows.slice(0, 9).map(row => row.kind)).toEqual(["message", "message"]);
    const diagnostic = { ...tool, explanation: "Provider failed" };
    timeline.apply({ reset: false, entries: [{ ordinal: 1, message: diagnostic, preview: "" }], count: 3 });
    expect(timeline.rows.slice(0, 9).map(row => (row.kind === "message" ? row.message.id : "activity"))).toEqual([
        user.id,
        tool.id,
        answer.id
    ]);
});

test("native acknowledgement preserves the pending user and execution keys", () =>
{
    const [user, tool, , answer] = structuredClone(richConversation.messages);
    assert.ok(user && tool && answer);
    const timeline = new ConversationTimeline();
    timeline.setWorking(true);
    timeline.apply({ reset: true, entries: entries([{ ...user, id: "pending-user" }]), count: 1 });
    const keys = timeline.rows.slice(0, 9).map(row => row.key);
    timeline.apply({ reset: false, entries: entries([user, answer, tool]), count: 3 });
    expect(timeline.rows.slice(0, 2).map(row => row.key)).toEqual(keys);
    expect(timeline.anchors[0]?.id).toBe(user.id);
});
