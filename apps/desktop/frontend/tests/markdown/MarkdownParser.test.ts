import { afterEach, describe, expect, it, test, vi } from "vitest";

import type { RootContent } from "hast";

import { MarkdownParser } from "../../src/markdown/MarkdownParser";
import { plainMarkdown } from "../../src/markdown/plain-text";

afterEach(() =>
{
    vi.useRealTimers();
});
describe("Markdown parser scheduling", () =>
{
    it("coalesces obsolete snapshots without publishing them", () =>
    {
        const worker = {
            onmessage: null,
            onerror: null,
            postMessage: vi.fn(),
            terminate: vi.fn()
        } as unknown as Worker;
        const parser = new MarkdownParser(() => worker);
        const owner = {};
        const publish = vi.fn<(nodes: RootContent[]) => void>();
        parser.submit(owner, "old", true, publish);
        parser.submit(owner, "middle", true, publish);
        parser.submit(owner, "new", true, publish);
        worker.onmessage?.call(worker, new MessageEvent("message", { data: { id: 1, nodes: [] } }));
        expect(publish).not.toHaveBeenCalled();
        expect(worker.postMessage).toHaveBeenLastCalledWith({ id: 2, owner: 1, source: "new", streaming: true });
        worker.onmessage?.call(worker, new MessageEvent("message", { data: { id: 2, nodes: [] } }));
        expect(publish).toHaveBeenCalledOnce();
    });
    it("does not deliver released messages and recovers from an unavailable Worker", () =>
    {
        const publish = vi.fn<(nodes: RootContent[]) => void>();
        const parser = new MarkdownParser(() =>
        {
            throw Error("Worker unavailable");
        });
        expect(() =>
        {
            parser.submit({}, "readable", false, publish);
        }).not.toThrow();
        expect(publish).toHaveBeenCalledWith(plainMarkdown("readable"));
        const worker = {
            onmessage: null,
            onerror: null,
            postMessage: vi.fn(),
            terminate: vi.fn()
        } as unknown as Worker;
        const next = new MarkdownParser(() => worker);
        const owner = {};
        publish.mockClear();
        next.submit(owner, "retired", true, publish);
        next.release(owner);
        worker.onmessage?.call(worker, new MessageEvent("message", { data: { id: 1, nodes: [] } }));
        expect(publish).not.toHaveBeenCalled();
    });
    it("isolates a stalled parse and restarts queued healthy messages", async () =>
    {
        vi.useFakeTimers();
        const worker = {
            onmessage: null,
            onerror: null,
            postMessage: vi.fn(),
            terminate: vi.fn()
        } as unknown as Worker;
        const parser = new MarkdownParser(() => worker);
        const first = vi.fn<(nodes: RootContent[]) => void>();
        const second = vi.fn<(nodes: RootContent[]) => void>();
        parser.submit({}, "first", false, first);
        parser.submit({}, "second", false, second);
        vi.advanceTimersByTime(5_000);
        expect(first).toHaveBeenCalledWith(plainMarkdown("first"));
        expect(second).not.toHaveBeenCalled();
        await Promise.resolve();
        vi.runAllTicks();
        expect(worker.postMessage).toHaveBeenLastCalledWith({ id: 2, owner: 2, source: "second", streaming: false });
        const nodes: RootContent[] = [{ type: "text", value: "parsed second" }];
        worker.onmessage?.call(worker, new MessageEvent("message", { data: { id: 2, nodes } }));
        expect(second).toHaveBeenCalledWith(nodes);
        expect(worker.terminate).toHaveBeenCalledOnce();
    });
});

describe("Markdown block identity", () =>
{
    it("retains unchanged nodes and isolates released owner generations", () =>
    {
        const worker = {
            onmessage: null,
            onerror: null,
            postMessage: vi.fn(),
            terminate: vi.fn()
        } as unknown as Worker;
        const parser = new MarkdownParser(() => worker);
        const key = {};
        const publish = vi.fn<(nodes: RootContent[]) => void>();
        const stable: RootContent = { type: "text", value: "stable" };
        const reply = (id: number, nodes: Array<RootContent | null>): void =>
        {
            worker.onmessage?.call(worker, new MessageEvent("message", { data: { id, nodes } }));
        };
        parser.submit(key, "stable", true, publish);
        reply(1, [stable]);
        parser.submit(key, "stable new", true, publish);
        reply(2, [null, { type: "text", value: "new" }]);
        expect(publish.mock.calls[1]?.[0][0]).toBe(stable);
        parser.submit(key, "obsolete", true, publish);
        parser.release(key);
        parser.submit(key, "replacement", false, publish);
        reply(3, [null]);
        expect(publish).toHaveBeenCalledTimes(2);
        reply(4, [{ type: "text", value: "replacement" }]);
        expect(publish).toHaveBeenLastCalledWith([{ type: "text", value: "replacement" }]);
        parser.release(key);
    });
});

test("late worker replies cannot retire the active replacement parse", async () =>
{
    const workers: Worker[] = [];
    const parser = new MarkdownParser(() =>
    {
        const worker = {
            onmessage: null,
            onerror: null,
            postMessage: vi.fn(),
            terminate: vi.fn()
        } as unknown as Worker;
        workers.push(worker);
        return worker;
    });
    const first = vi.fn<(nodes: RootContent[]) => void>();
    const second = vi.fn<(nodes: RootContent[]) => void>();
    parser.submit({}, "failed", false, first);
    parser.submit({}, "healthy", false, second);
    const old = workers[0];
    if (!old)
    {
        throw new Error("Missing worker");
    }
    const stale = old.onmessage;
    old.onerror?.call(old, new ErrorEvent("error"));
    await Promise.resolve();
    stale?.call(old, new MessageEvent("message", { data: { id: 1, nodes: [] } }));
    const replacement = workers[1];
    if (!replacement)
    {
        throw new Error("Missing replacement worker");
    }
    const nodes = [{ type: "text", value: "healthy" }];
    replacement.onmessage?.call(replacement, new MessageEvent("message", { data: { id: 2, nodes } }));
    expect(second).toHaveBeenCalledWith(nodes);
});
