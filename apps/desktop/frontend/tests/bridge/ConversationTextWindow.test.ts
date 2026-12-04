import { expect, test, vi } from "vitest";

import { ConversationTextWindow } from "../../src/bridge/ConversationTextWindow";

import type { ConversationMessage } from "../../src/generated/ConversationMessage";
import type { TextChunk } from "../../src/generated/TextChunk";
import type { TextRead } from "../../src/generated/TextRead";

test("message reads remain serial when a streaming revision replaces the visible window", async () =>
{
    const first = Promise.withResolvers<TextChunk>();
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockImplementationOnce(async () => first.promise)
        .mockImplementation(async request => ({ ...request, value: "current" }));
    const publish = vi.fn<(id: string, result: Error | TextChunk) => void>();
    const window = new ConversationTextWindow(read, publish);
    window.replace([_message("one", "old"), _message("two", "old")]);
    await Promise.resolve();
    window.replace([_message("one", "new"), _message("two", "new")]);
    expect(read).toHaveBeenCalledTimes(1);
    first.resolve({ documentId: "one", revision: "old", index: 0, value: "stale" });
    await window.settled();
    expect(read.mock.calls.map(([request]) => [request.documentId, request.revision]))
        .toEqual([["one", "old"], ["one", "new"], ["two", "new"]]);
    expect(publish.mock.calls.map(([id, chunk]) => [id, chunk instanceof Error ? chunk.message : chunk.value])).toEqual(
        [["one", "current"], [
            "two",
            "current"
        ]]
    );
});

test("hidden windows discard in-flight results and resume only their latest publication", async () =>
{
    const pending = Promise.withResolvers<TextChunk>();
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockImplementationOnce(async () => pending.promise)
        .mockImplementation(async request => ({ ...request, value: "visible" }));
    const publish = vi.fn<(id: string, result: Error | TextChunk) => void>();
    const window = new ConversationTextWindow(read, publish);
    window.replace([_message("one", "old"), _message("two", "old")]);
    await Promise.resolve();
    window.setActive(false);
    window.replace([_message("three", "new")]);
    pending.resolve({ documentId: "one", revision: "old", index: 0, value: "stale" });
    await window.settled();
    expect(publish).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledTimes(1);
    window.setActive(true);
    await window.settled();
    expect(publish).toHaveBeenCalledExactlyOnceWith("three", {
        documentId: "three",
        revision: "new",
        index: 0,
        value: "visible"
    });
});

test("one failed message does not prevent later messages and mismatched replies fail explicitly", async () =>
{
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockRejectedValueOnce(new Error("unavailable"))
        .mockResolvedValueOnce({ documentId: "foreign", revision: "r1", index: 0, value: "wrong" })
        .mockImplementation(async request => ({ ...request, value: "last" }));
    const publish = vi.fn<(id: string, result: Error | TextChunk) => void>();
    const window = new ConversationTextWindow(read, publish);
    window.replace([_message("one"), _message("two"), _message("three")]);
    await window.settled();
    expect(publish.mock.calls[0]?.[1]).toBeInstanceOf(Error);
    expect(publish.mock.calls[1]?.[1]).toBeInstanceOf(Error);
    expect(publish.mock.calls[2]?.[1]).toMatchObject({ value: "last" });
    window.retry("one");
    await window.settled();
    expect(read).toHaveBeenCalledTimes(4);
    expect(publish.mock.calls[3]?.[1]).toMatchObject({ documentId: "one", value: "last" });
    window.retry("not-published");
    await window.settled();
    expect(read).toHaveBeenCalledTimes(4);
});

function _message(id: string, revision = "r1"): ConversationMessage
{
    return {
        id,
        role: "assistant",
        severity: null,
        label: null,
        document: { id, revision, utf16Length: 4, lineCount: 1, maxLineLength: 4, totalChunks: 1 }
    };
}

test("streaming rereads only changed documents and evicted history does not grow a cache", async () =>
{
    const read = vi.fn(async (request: TextRead): Promise<TextChunk> => ({ ...request, value: "text" }));
    const window = new ConversationTextWindow(read, () =>
    {});
    window.replace([_message("one"), _message("two")]);
    await window.settled();
    window.replace([_message("one"), _message("two", "r2")]);
    await window.settled();
    expect(read).toHaveBeenCalledTimes(3);
    window.replace([]);
    await window.settled();
    window.replace([_message("one")]);
    await window.settled();
    expect(read).toHaveBeenCalledTimes(4);
});

test("preview continuation shares the prefix lane and retired queued reads never reach the host", async () =>
{
    const pending = Promise.withResolvers<TextChunk>();
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockImplementationOnce(async () => pending.promise)
        .mockImplementation(async request => ({ ...request, value: "next" }));
    const window = new ConversationTextWindow(read, () =>
    {});
    const first = _message("one");
    first.document.totalChunks = 2;
    window.replace([first, _message("two")]);
    await Promise.resolve();
    const continuation = window.read({ documentId: "one", revision: "r1", index: 1 });
    const rejected = expect(continuation).rejects.toThrow("no longer available");
    window.replace([_message("two")]);
    expect(read).toHaveBeenCalledTimes(1);
    pending.resolve({ documentId: "one", revision: "r1", index: 0, value: "old" });
    await rejected;
    await window.settled();
    expect(read.mock.calls.map(([request]) => [request.documentId, request.index])).toEqual([["one", 0], ["two", 0]]);
});

test("a continuation waits behind a live prefix instead of opening a second host read", async () =>
{
    const pending = Promise.withResolvers<TextChunk>();
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockImplementationOnce(async () => pending.promise)
        .mockImplementation(async request => ({ ...request, value: "next" }));
    const window = new ConversationTextWindow(read, () =>
    {});
    const message = _message("one");
    message.document.totalChunks = 2;
    window.replace([message]);
    await Promise.resolve();
    const continuation = window.read({ documentId: "one", revision: "r1", index: 1 });
    await Promise.resolve();
    expect(read).toHaveBeenCalledTimes(1);
    pending.resolve({ documentId: "one", revision: "r1", index: 0, value: "first" });
    expect(await continuation).toMatchObject({ index: 1, value: "next" });
    await window.settled();
    expect(read).toHaveBeenCalledTimes(2);
});

test("a publication arriving between drain completion and owner release still starts reading", async () =>
{
    const read = vi.fn(async (request: TextRead): Promise<TextChunk> => ({ ...request, value: "text" }));
    const delivered: string[] = [];
    const window = new ConversationTextWindow(read, id =>
    {
        delivered.push(id);
        if (id === "one")
        {
            queueMicrotask(() =>
            {
                window.replace([_message("one"), _message("two")]);
            });
        }
    });
    window.replace([_message("one")]);
    await window.settled();
    expect(delivered).toEqual(["one", "two"]);
});

test("revoked reads wait for a fresh publication even when document bytes remain unchanged", async () =>
{
    const read = vi.fn<(request: TextRead) => Promise<TextChunk>>()
        .mockRejectedValueOnce({ kind: "host", code: "textSourceChanged" })
        .mockImplementation(async request => ({ ...request, value: "current" }));
    const publish = vi.fn<(id: string, result: Error | TextChunk) => void>();
    const window = new ConversationTextWindow(read, publish);
    window.replace([_message("one")]);
    await window.settled();
    expect(read).toHaveBeenCalledTimes(1);
    expect(publish).not.toHaveBeenCalled();
    window.replace([_message("one")]);
    await window.settled();
    expect(read).toHaveBeenCalledTimes(2);
    expect(publish.mock.calls[0]?.[1]).toMatchObject({ value: "current" });
    window.replace([_message("one")]);
    await window.settled();
    expect(read).toHaveBeenCalledTimes(2);
});
