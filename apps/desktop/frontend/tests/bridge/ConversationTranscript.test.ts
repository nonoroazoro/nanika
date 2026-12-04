import { expect, test } from "vitest";

import { ConversationTranscript } from "../../src/bridge/ConversationTranscript";

import type { SourceChunk } from "../../src/generated/SourceChunk";
import type { TranscriptEntry } from "../../src/generated/TranscriptEntry";

const entry = (ordinal: number): TranscriptEntry => ({
    ordinal,
    preview: `Question ${ordinal}`,
    message: {
        id: `message-${ordinal}`,
        role: "user",
        severity: null,
        label: null,
        document: {
            id: `document-${ordinal}`,
            revision: "1",
            totalChunks: 1,
            utf16Length: 1,
            lineCount: 1,
            maxLineLength: 1
        }
    }
});

test("an index scan completes during streaming and applies the following delta", async () =>
{
    const published: TranscriptEntry[][] = [];
    const calls: number[] = [];
    const initialSource = { id: "session", revision: 1, count: 130 };
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript" || request.read.kind !== "index")
        {
            throw Error("unexpected read");
        }
        const { source, offset, since } = request.read;
        calls.push(since);
        if (offset === 64 && source.revision === 1)
        {
            transcript.replace({ ...source, revision: 2, count: 131 });
        }
        const start = since ? 130 : offset;
        const end = Math.min(start + 64, source.count);
        return {
            kind: "transcript",
            source,
            offset,
            next: end < source.count ? end : null,
            entries: Array.from({ length: end - start }, (_, index) => entry(start + index))
        };
    }, entries =>
    {
        published.push([...entries]);
    });
    transcript.replace(initialSource);
    await expect.poll(() => published.at(-1)?.length).toBe(131);
    expect(published.map(items => items.length)).toEqual([0, 130, 131]);
    expect(calls).toEqual([0, 0, 0, 1]);
    expect(published.at(-1)?.[129]?.message.id).toBe("message-129");
});

test("late results cannot restore a replaced conversation", async () =>
{
    let complete!: (result: SourceChunk) => void;
    const published: TranscriptEntry[][] = [];
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript" || request.read.kind !== "index")
        {
            throw Error("unexpected read");
        }
        const { source, offset } = request.read;
        if (source.id === "old")
        {
            return new Promise(resolve =>
            {
                complete = resolve;
            });
        }
        return { kind: "transcript", source, offset, next: null, entries: [] };
    }, entries =>
    {
        published.push([...entries]);
    });
    const old = { id: "old", revision: 1, count: 1 };
    transcript.replace(old);
    await expect.poll(() => !!complete).toBe(true);
    transcript.replace({ id: "new", revision: 1, count: 0 });
    complete({ kind: "transcript", source: old, offset: 0, next: null, entries: [entry(0)] });
    await expect.poll(() => published.length).toBe(3);
    expect(published.every(entries => entries.length === 0)).toBe(true);
});

test("duplicate identities across index pages fail without publishing corrupt entries", async () =>
{
    const failures: Error[] = [];
    const published: TranscriptEntry[][] = [];
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript" || request.read.kind !== "index")
        {
            throw Error("unexpected read");
        }
        const { source, offset } = request.read;
        const item = entry(offset);
        item.message.document.id = "same-document";
        return { kind: "transcript", source, offset, next: offset === 0 ? 1 : null, entries: [item] };
    }, (entries, error) =>
    {
        published.push([...entries]);
        if (error)
        {
            failures.push(error);
        }
    });
    transcript.replace({ id: "source", revision: 1, count: 2 });
    await expect.poll(() => failures.length).toBe(1);
    expect(failures[0]?.message).toContain("duplicate identities");
    expect(published.every(entries => entries.length === 0)).toBe(true);
});

test("a body reply loses authority when its transcript is replaced", async () =>
{
    let finish!: (result: SourceChunk) => void;
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript")
        {
            throw Error("unexpected read");
        }
        if (request.read.kind === "text")
        {
            return new Promise(resolve =>
            {
                finish = resolve;
            });
        }
        return { kind: "transcript", source: request.read.source, offset: 0, next: null, entries: [] };
    }, () =>
    {});
    transcript.replace({ id: "old", revision: 1, count: 0 });
    const result = transcript.text({ documentId: "body", revision: "1", index: 0 });
    const assertion = expect(result).rejects.toThrow("superseded");
    await expect.poll(() => !!finish).toBe(true);
    transcript.replace({ id: "new", revision: 1, count: 0 });
    finish({ kind: "text", chunk: { documentId: "body", revision: "1", index: 0, value: "old content" } });
    await assertion;
});

test("a delta preserves unchanged records and publishes only changed ordinals", async () =>
{
    const snapshots: TranscriptEntry[][] = [];
    const changes: number[][] = [];
    const original = [entry(0), entry(1), entry(2)];
    const updated = { ...entry(2), message: { ...entry(2).message, label: "Updated" } };
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript" || request.read.kind !== "index")
        {
            throw Error("Unexpected request");
        }
        return {
            kind: "transcript",
            source: request.read.source,
            offset: 0,
            next: null,
            entries: request.read.since === 0 ? original : [updated]
        };
    }, (items, error, change) =>
    {
        if (error)
        {
            throw error;
        }
        if (change?.count)
        {
            snapshots.push(items);
            changes.push(change.entries.map(item => item.ordinal));
        }
    });
    transcript.replace({ id: "source", revision: 1, count: 3 });
    await expect.poll(() => snapshots.length).toBe(1);
    transcript.replace({ id: "source", revision: 2, count: 3 });
    await expect.poll(() => snapshots.length).toBe(2);
    expect(snapshots[1]).toBe(snapshots[0]);
    expect(snapshots[1]?.[0]).toBe(original[0]);
    expect(snapshots[1]?.[2]).toBe(updated);
    expect(changes).toEqual([[0, 1, 2], [2]]);
});

test("a newer revision during paging retries the newer revision instead of publishing an error", async () =>
{
    let releaseFirst!: () => void;
    const published: Array<{ count: number; error?: string; }> = [];
    const transcript = new ConversationTranscript(async request =>
    {
        if (request.kind !== "transcript" || request.read.kind !== "index")
        {
            throw Error("Unexpected request");
        }
        if (request.read.source.revision === 1)
        {
            await new Promise<void>(resolve =>
            {
                releaseFirst = resolve;
            });
            throw new Error("stale revision");
        }
        return {
            kind: "transcript",
            source: request.read.source,
            offset: 0,
            next: null,
            entries: [entry(0), entry(1)]
        };
    }, (entries, error) =>
    {
        published.push({ count: entries.length, error: error?.message });
    }, failure => new Error(`formatted:${String((failure as { code?: string; }).code ?? failure)}`));
    transcript.replace({ id: "source", revision: 1, count: 1 });
    await expect.poll(() => !!releaseFirst).toBe(true);
    transcript.replace({ id: "source", revision: 2, count: 2 });
    releaseFirst();
    await expect.poll(() => published.some(item => item.count === 2)).toBe(true);
    expect(published.every(item => item.error === undefined)).toBe(true);
});
