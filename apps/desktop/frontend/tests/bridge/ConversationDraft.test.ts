import { expect, test } from "vitest";

import { ConversationDraft } from "../../src/bridge/ConversationDraft";
import { conversationView } from "../fixtures/conversation";

import type { ConversationMessage } from "../../src/generated/ConversationMessage";

const authority = { routeId: 1, binding: "session-binding", nextSubmission: 1, consumedPermissions: [] };

test("successive explicit submissions remain available and only the latest admission clears text", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const view = structuredClone(conversationView);
    draft.edit("hello");
    expect(draft.submit(view, authority)).toMatchObject({ submission_id: 1, text: "hello" });
    expect(draft.submit(view, authority)).toMatchObject({ submission_id: 2, text: "hello" });
    draft.update(view);
    expect(draft.text).toBe("hello");
    view.operation = { submissionId: 1, state: { kind: "admitted" } };
    draft.update(view);
    expect(draft.pending).toBe(true);
    view.operation.submissionId = 2;
    draft.update(view);
    expect(draft.text).toBe("");
    expect(draft.pending).toBe(false);
});

test("edits returning to the submitted string still survive its late acknowledgement", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    draft.edit("hello");
    draft.submit(conversationView, authority);
    draft.edit("hello again");
    draft.edit("hello");
    draft.update({ ...conversationView, operation: { submissionId: 1, state: { kind: "completed" } } });
    expect(draft.text).toBe("hello");
});

test("composition owns text and transport failures preserve it without replay", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    draft.edit("你好");
    draft.compose(true);
    expect(draft.submit(conversationView, authority)).toBeNull();
    draft.compose(false);
    draft.submit(conversationView, authority);
    draft.fail(2);
    expect(draft.pending).toBe(true);
    draft.fail(1);
    expect(draft.text).toBe("你好");
    expect(draft.submit(conversationView, authority)).toMatchObject({ submission_id: 2 });
    expect(draft.submit(conversationView, { ...authority, nextSubmission: 2 }))
        .toMatchObject({ submission_id: 3 });
    draft.compose(true);
    draft.update({ ...conversationView, operation: { submissionId: 3, state: { kind: "admitted" } } });
    expect(draft.text).toBe("你好");
});

test("explicit retry skips failed IDs and ignores their late replies without wrapping", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    draft.edit("keep me");
    draft.submit(conversationView, authority);
    draft.fail(1);
    expect(draft.submit(conversationView, authority)).toMatchObject({ submission_id: 2 });
    draft.update({ ...conversationView, operation: { submissionId: 1, state: { kind: "admitted" } } });
    expect(draft.pending).toBe(true);
    expect(draft.text).toBe("keep me");
    draft.fail(2);
    expect(draft.submit(conversationView, { ...authority, nextSubmission: 0xffffffff }))
        .toMatchObject({ submission_id: 0xffffffff });
    draft.fail(0xffffffff);
    expect(draft.submit(conversationView, authority)).toBeNull();
});

test("foreign or exhausted authority and disabled controls cannot submit", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    draft.edit("hello");
    for (
        const changed of [
            undefined,
            { ...authority, routeId: 2 },
            { ...authority, binding: "other" },
            { ...authority, nextSubmission: null },
            { ...authority, nextSubmission: 0 }
        ]
    )
    {
        expect(draft.submit(conversationView, changed)).toBeNull();
    }
    const view = structuredClone(conversationView);
    view.actions.forEach(action =>
    {
        action.enabled = false;
    });
    expect(draft.submit(view, authority)).toBeNull();
    view.actions.forEach(action =>
    {
        action.enabled = true;
    });
    view.composer.maxChars = 2;
    expect(draft.submit(view, authority)).toBeNull();
    draft.edit("🌏你");
    expect(draft.submit(view, authority)).not.toBeNull();
    draft.update({ ...view, operation: { submissionId: 1, state: { kind: "failed", message: "Rejected" } } });
    expect(draft.text).toBe("🌏你");
});

test("history skips non-user messages, respects bounds and restores the unsent draft", async () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const messages = _messages("first", "second");
    const [first] = _messages("assistant");
    if (!first)
    {
        throw new Error("Missing fixture message");
    }
    messages.splice(1, 0, { ...first, role: "assistant" });
    const read = async (message: ConversationMessage): Promise<string> => message.id;
    draft.edit("unfinished 中文");
    expect(draft.canRecall(1, messages)).toBe(false);
    expect(await draft.recall(-1, messages, read)).toBe(true);
    expect(draft.text).toBe("second");
    draft.edit("edited second");
    await draft.recall(-1, messages, read);
    expect(draft.text).toBe("first");
    expect(draft.canRecall(-1, messages)).toBe(false);
    expect(await draft.recall(-1, messages, read)).toBe(false);
    await draft.recall(1, messages, read);
    expect(draft.text).toBe("second");
    await draft.recall(1, messages, read);
    expect(draft.text).toBe("unfinished 中文");
    expect(draft.canRecall(1, messages)).toBe(false);
});

test("late history reads cannot replace edits, composition or a submitted draft", async () =>
{
    for (const interrupt of ["edit", "compose", "submit"])
    {
        const draft = new ConversationDraft(1, "session-binding", "composer");
        const messages = _messages("older");
        const reply = Promise.withResolvers<string>();
        draft.edit("original");
        const recalling = draft.recall(-1, messages, async () => reply.promise);
        expect(await draft.recall(-1, messages, async () => "duplicate")).toBe(false);
        if (interrupt === "edit")
        {
            draft.edit("new draft");
        }
        else if (interrupt === "compose")
        {
            draft.compose(true);
            draft.compose(false);
        }
        else
        {
            draft.submit(conversationView, authority);
            draft.fail(1);
        }
        reply.resolve("older");
        expect(await recalling).toBe(false);
        expect(draft.text).toBe(interrupt === "edit" ? "new draft" : "original");
        await draft.recall(-1, messages, async () => "older");
        await draft.recall(1, messages, async () => "older");
        expect(draft.text).toBe(interrupt === "edit" ? "new draft" : "original");
    }
});

test("failed history reads preserve text and cursor and stale failures are ignored", async () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const messages = _messages("first", "second");
    draft.edit("keep draft");
    await expect(draft.recall(-1, messages, async () =>
    {
        throw new Error("Unavailable");
    })).rejects.toThrow("Unavailable");
    expect(draft.text).toBe("keep draft");
    await draft.recall(-1, messages, async message => message.id);
    expect(draft.text).toBe("second");
    const reply = Promise.withResolvers<string>();
    const recalling = draft.recall(-1, messages, async () => reply.promise);
    draft.edit("native edit");
    reply.reject(new Error("stale"));
    expect(await recalling).toBe(false);
    expect(draft.text).toBe("native edit");
});

test("accepted input resets history while route bindings keep independent cursors", async () =>
{
    const messages = _messages("old");
    const draft = new ConversationDraft(1, "session-binding", "composer");
    await draft.recall(-1, messages, async message => message.id);
    draft.edit("new");
    draft.submit(conversationView, authority);
    expect(draft.canRecall(-1, messages)).toBe(false);
    draft.update({ ...conversationView, operation: { submissionId: 1, state: { kind: "admitted" } } });
    expect(draft.text).toBe("");
    await draft.recall(-1, _messages("old", "new"), async message => message.id);
    expect(draft.text).toBe("new");
    const other = new ConversationDraft(2, "other-session", "composer");
    expect(other.canRecall(1, messages)).toBe(false);
    expect(other.text).toBe("");
});

function _messages(...texts: string[]): ConversationMessage[]
{
    return texts.map(text => ({
        id: text,
        role: "user",
        severity: null,
        label: null,
        document: {
            id: text,
            revision: "1",
            utf16Length: text.length,
            lineCount: 1,
            maxLineLength: text.length,
            totalChunks: 1
        }
    }));
}

test("ordered attachments survive history recall and late acknowledgements", async () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const parts = [
        { kind: "text" as const, text: "Compare " },
        { kind: "file" as const, id: "image-1", name: "image.png", path: "/tmp/image.png", size: 42, image: true },
        { kind: "text" as const, text: " with this" }
    ];
    draft.editParts(parts);
    const event = draft.submit(conversationView, authority);
    expect(event).toMatchObject({ kind: "promptSubmitted", parts });
    draft.editParts([...parts, { kind: "text", text: " newer edit" }]);
    draft.update({ ...conversationView, operation: { submissionId: 1, state: { kind: "admitted" } } });
    expect(draft.parts).toHaveLength(4);
    const saved = draft.parts;
    const messages = _messages("older");
    await draft.recall(-1, messages, async () => "old prompt");
    expect(draft.parts).toEqual([{ kind: "text", text: "old prompt" }]);
    await draft.recall(1, messages, async () => "old prompt");
    expect(draft.parts).toEqual(saved);
    draft.submit(conversationView, authority);
    draft.update({ ...conversationView, operation: { submissionId: 2, state: { kind: "admitted" } } });
    expect(draft.parts).toEqual([]);
});

test("mounted observers receive asynchronous edits and unsubscribe on unmount", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const first: string[] = [];
    const second: string[] = [];
    const detach = draft.subscribe(() =>
    {
        first.push(draft.text);
    });
    draft.edit("original");
    detach();
    const finish = draft.subscribe(() =>
    {
        second.push(draft.text);
    });
    draft.editParts([...draft.parts, {
        kind: "file",
        id: "late",
        name: "late.png",
        path: "/tmp/late.png",
        size: 42,
        image: true
    }]);
    expect(first).toEqual(["", "original"]);
    expect(second).toEqual(["original", "originallate.png"]);
    draft.submit(conversationView, authority);
    draft.update({ ...conversationView, operation: { submissionId: 1, state: { kind: "admitted" } } });
    expect(second.at(-1)).toBe("");
    finish();
});

test("attachment admission is bounded for both mounted and detached editors", () =>
{
    const draft = new ConversationDraft(1, "session-binding", "composer");
    const files = Array.from(
        { length: 16 },
        (_, index) => ({
            kind: "file" as const,
            id: String(index),
            name: "file.txt",
            path: "/tmp/file.txt",
            size: 10,
            image: false
        })
    );
    draft.insertFiles(files);
    expect(draft.parts).toHaveLength(16);
    const extra = {
        kind: "file" as const,
        id: "extra",
        name: "extra.txt",
        path: "/tmp/extra.txt",
        size: 10,
        image: false
    };
    let inserted = false;
    expect(() =>
    {
        draft.insertFiles([extra], () =>
        {
            inserted = true;
        });
    }).toThrow("16 files");
    expect(() =>
    {
        draft.insertFiles([extra]);
    }).toThrow("16 files");
    expect(inserted).toBe(false);
    expect(draft.parts).toHaveLength(16);
    draft.reportError("File no longer exists");
    let displayed = "";
    const dispose = draft.subscribe(() =>
    {
        displayed = draft.error;
    });
    expect(displayed).toBe("File no longer exists");
    draft.reportError("");
    expect(displayed).toBe("");
    dispose();
});
