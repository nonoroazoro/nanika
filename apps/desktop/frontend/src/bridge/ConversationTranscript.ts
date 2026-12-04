import type { TranscriptChange } from "./TranscriptChange";
import type { SourceChunk } from "../generated/SourceChunk";
import type { SourceRead } from "../generated/SourceRead";
import type { TextChunk } from "../generated/TextChunk";
import type { TextRead } from "../generated/TextRead";
import type { TranscriptEntry } from "../generated/TranscriptEntry";
import type { TranscriptSource } from "../generated/TranscriptSource";

/** Complete ordered metadata, independent of mounted rows and body residency. */
export class ConversationTranscript
{
    private _source: TranscriptSource | null = null;
    private _entries: TranscriptEntry[] = [];
    private _revision = 0;
    private readonly _identities = new Map<string, number>();
    private readonly _documents = new Map<string, number>();
    private _active = true;
    private _running = false;
    private _tail: Promise<unknown> = Promise.resolve();
    private readonly _read: (request: SourceRead) => Promise<SourceChunk>;
    private readonly _publish: (entries: TranscriptEntry[], error?: Error, change?: TranscriptChange) => void;
    private readonly _formatError: (error: unknown) => Error;

    constructor(
        read: (request: SourceRead) => Promise<SourceChunk>,
        publish: (entries: TranscriptEntry[], error?: Error, change?: TranscriptChange) => void,
        formatError: (error: unknown) => Error = error => (error instanceof Error ? error : new Error(String(error)))
    )
    {
        this._read = read;
        this._publish = publish;
        this._formatError = formatError;
    }

    replace(source: TranscriptSource): void
    {
        if (source.id !== this._source?.id)
        {
            this._entries = [];
            this._revision = 0;
            this._identities.clear();
            this._documents.clear();
            this._publish([], undefined, { reset: true, entries: [], count: 0 });
        }
        this._source = source;
        void this._refresh();
    }

    setActive(active: boolean): void
    {
        this._active = active;
        if (active)
        {
            void this._refresh();
        }
    }

    async text(read: TextRead): Promise<TextChunk>
    {
        const source = this._source;
        if (!source || !this._active)
        {
            throw new Error("Transcript is not available");
        }
        const result = await this._request({ kind: "transcript", read: { kind: "text", source, read } });
        if (this._source?.id !== source.id)
        {
            throw new Error("Transcript read was superseded");
        }
        if (result.kind !== "text")
        {
            throw new Error("Unexpected transcript text response");
        }
        return result.chunk;
    }

    private async _request(read: SourceRead): Promise<SourceChunk>
    {
        const result = this._tail.then(async () =>
        {
            if (!this._active || read.kind !== "transcript" || this._source?.id !== read.read.source.id)
            {
                throw new Error("Transcript read was superseded");
            }
            return this._read(read);
        });
        this._tail = result.catch(() => undefined);
        return result;
    }

    private async _refresh(): Promise<void>
    {
        if (this._running || !this._active)
        {
            return;
        }
        this._running = true;
        try
        {
            while (this._active && this._source && this._revision !== this._source.revision)
            {
                const source = this._source;
                const updates = new Map<number, TranscriptEntry>();
                const initial = this._revision === 0;
                let offset: number | null = 0;
                try
                {
                    do
                    {
                        const result = await this._request({
                            kind: "transcript",
                            read: { kind: "index", source, offset, since: this._revision }
                        });
                        if (!this._active || this._source?.id !== source.id)
                        {
                            break;
                        }
                        if (
                            result.kind !== "transcript" || result.source.id !== source.id
                            || result.source.revision !== source.revision || result.offset !== offset
                        )
                        {
                            throw new Error("Transcript index identity changed");
                        }
                        for (const entry of result.entries)
                        {
                            updates.set(entry.ordinal, entry);
                        }
                        offset = result.next ?? null;
                    }
                    while (offset !== null);
                    if (!this._active)
                    {
                        break;
                    }
                    if (this._source?.id !== source.id)
                    {
                        continue;
                    }
                    if (source.count < this._entries.length || (initial && updates.size !== source.count))
                    {
                        throw new Error("Transcript index is incomplete");
                    }
                    for (let ordinal = this._entries.length; ordinal < source.count; ordinal++)
                    {
                        if (!updates.has(ordinal))
                        {
                            throw new Error("Transcript index is incomplete");
                        }
                    }
                    const identities = new Set<string>();
                    const documents = new Set<string>();
                    for (const [ordinal, entry] of updates)
                    {
                        const identityOwner = this._identities.get(entry.message.id);
                        const documentOwner = this._documents.get(entry.message.document.id);
                        if (
                            identities.has(entry.message.id) || documents.has(entry.message.document.id)
                            || (identityOwner !== undefined && identityOwner !== ordinal && !updates.has(identityOwner))
                            || (documentOwner !== undefined && documentOwner !== ordinal && !updates.has(documentOwner))
                        )
                        {
                            throw new Error("Transcript index contains duplicate identities");
                        }
                        identities.add(entry.message.id);
                        documents.add(entry.message.document.id);
                    }
                    for (const ordinal of updates.keys())
                    {
                        const previous = this._entries[ordinal];
                        if (previous)
                        {
                            this._identities.delete(previous.message.id);
                            this._documents.delete(previous.message.document.id);
                        }
                    }
                    for (const [ordinal, entry] of updates)
                    {
                        this._entries[ordinal] = entry;
                        this._identities.set(entry.message.id, ordinal);
                        this._documents.set(entry.message.document.id, ordinal);
                    }
                    this._revision = source.revision;
                    this._publish(this._entries, undefined, {
                        reset: initial,
                        entries: [...updates.values()],
                        count: source.count
                    });
                }
                catch (error)
                {
                    if (!this._active)
                    {
                        break;
                    }
                    if (this._source?.id !== source.id || this._source.revision !== source.revision)
                    {
                        continue;
                    }
                    this._publish(this._entries, this._formatError(error));
                    break;
                }
            }
        }
        finally
        {
            this._running = false;
        }
    }
}
