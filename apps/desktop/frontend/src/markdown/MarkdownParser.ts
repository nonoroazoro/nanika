import type { RootContent } from "hast";

import { plainMarkdown } from "./plain-text";

/** One worker, one queued snapshot per mounted message, no work retained after release. */
export class MarkdownParser
{
    private _worker: Worker | null = null;
    private _sequence = 0;
    private _ownerSequence = 0;
    private readonly _blocks = new Map<object, { id: number; nodes: RootContent[]; }>();
    private _watchdog: ReturnType<typeof setTimeout> | null = null;
    private _active: {
        id: number;
        key: object;
        owner: number;
        publish: (nodes: RootContent[]) => void;
        source: string;
    } | null = null;

    private readonly _queue = new Map<
        object,
        { publish: (nodes: RootContent[]) => void; source: string; streaming: boolean; }
    >();

    private readonly _createWorker: () => Worker;

    constructor(
        createWorker: () => Worker = () => new Worker(new URL("./worker.ts", import.meta.url), { type: "module" })
    )
    {
        this._createWorker = createWorker;
    }

    submit(key: object, source: string, streaming: boolean, publish: (nodes: RootContent[]) => void): void
    {
        if (!this._blocks.has(key))
        {
            this._blocks.set(key, { id: ++this._ownerSequence, nodes: [] });
        }
        this._queue.set(key, { source, streaming, publish });
        this._advance();
    }

    release(key: object): void
    {
        this._queue.delete(key);
        const cached = this._blocks.get(key);
        if (cached)
        {
            this._worker?.postMessage({ release: cached.id });
            this._blocks.delete(key);
        }
        if (this._active?.key === key)
        {
            this._active.publish = () =>
            {};
        }
    }

    private _advance(): void
    {
        if (this._active || !this._queue.size)
        {
            return;
        }
        const entry = this._queue.entries().next().value;
        if (!entry)
        {
            return;
        }
        const [key, request] = entry;
        const owner = this._blocks.get(key);
        if (!owner)
        {
            return;
        }
        this._queue.delete(key);
        this._active = {
            id: ++this._sequence,
            owner: owner.id,
            key,
            publish: request.publish,
            source: request.source
        };
        try
        {
            if (!this._worker)
            {
                this._worker = this._createWorker();
                this._worker.onmessage = (event: MessageEvent<{ id: number; nodes: Array<RootContent | null>; }>) =>
                {
                    if (this._active?.id !== event.data.id)
                    {
                        return;
                    }
                    if (this._watchdog)
                    {
                        clearTimeout(this._watchdog);
                    }
                    this._watchdog = null;
                    const active = this._active;
                    this._active = null;
                    if (active?.id === event.data.id)
                    {
                        const cached = this._blocks.get(active.key);
                        if (cached?.id === active.owner)
                        {
                            const nodes: RootContent[] = [];
                            for (const [index, node] of event.data.nodes.entries())
                            {
                                const value = node ?? cached.nodes[index];
                                if (!value)
                                {
                                    this._active = active;
                                    this._fail();
                                    return;
                                }
                                nodes.push(value);
                            }
                            cached.nodes = nodes;
                            if (!this._queue.has(active.key))
                            {
                                active.publish(nodes);
                            }
                        }
                    }
                    this._advance();
                };
                this._worker.onerror = () =>
                {
                    this._fail();
                };
            }
            // Bound a pathological parse; source text remains readable on failure.
            this._watchdog = setTimeout(() =>
            {
                this._fail();
            }, 5_000);
            this._worker.postMessage({
                id: this._sequence,
                owner: owner.id,
                source: request.source,
                streaming: request.streaming
            });
        }
        catch
        {
            this._fail();
        }
    }

    private _fail(): void
    {
        if (this._watchdog)
        {
            clearTimeout(this._watchdog);
        }
        this._watchdog = null;
        if (this._worker)
        {
            this._worker.onmessage = null;
            this._worker.onerror = null;
            this._worker.terminate();
        }
        this._worker = null;
        const failed = this._active;
        this._active = null;
        if (failed && !this._queue.has(failed.key))
        {
            failed.publish(plainMarkdown(failed.source));
        }
        // A failed parse owns only its message. Yield before restarting so repeated
        // worker-construction failures cannot recurse through the waiting queue.
        queueMicrotask(() =>
        {
            this._advance();
        });
    }
}

export const markdownParser = new MarkdownParser();
