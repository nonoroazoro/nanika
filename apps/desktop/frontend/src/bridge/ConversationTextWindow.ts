import { operationFailure } from "../localization/operation-errors";

import type { ConversationMessage } from "../generated/ConversationMessage";
import type { TextChunk } from "../generated/TextChunk";
import type { TextRead } from "../generated/TextRead";

/**
 * Load message prefixes through the host's single pending text-read lane.
 * A viewport change revokes offscreen deliveries without another concurrent request.
 */
export class ConversationTextWindow
{
    private _generation = 0;
    private _messages: readonly ConversationMessage[] = [];
    private _active = true;
    private _delivered = new Set<string>();
    private _retryOnPublication = new Set<string>();
    private _running: Promise<void> | null = null;
    private _tail: Promise<void> = Promise.resolve();
    private _queued = 0;
    private readonly _read: (request: TextRead) => Promise<TextChunk>;
    private readonly _formatError: (error: unknown) => Error;
    private readonly _publish: (messageId: string, result: Error | TextChunk) => void;

    constructor(
        read: (request: TextRead) => Promise<TextChunk>,
        publish: (messageId: string, result: Error | TextChunk) => void,
        formatError: (error: unknown) => Error = error => (error instanceof Error ? error : new Error(String(error)))
    )
    {
        this._read = read;
        this._publish = publish;
        this._formatError = formatError;
    }

    /**
     * Update visible descriptors without changing the authoritative transcript.
     * @param messages Current immutable message descriptors
     */
    replace(messages: readonly ConversationMessage[]): void
    {
        this._messages = messages;
        const current = new Set(messages.map(message => this._key(message)));
        this._delivered = new Set(
            [...this._delivered].filter(key => current.has(key) && !this._retryOnPublication.has(key))
        );
        this._retryOnPublication.clear();
        this._generation++;
        this._start();
    }

    /**
     * Stop starting reads when hidden or disposed. In-flight replies lose delivery authority.
     * @param active Whether the window may read content
     */
    setActive(active: boolean): void
    {
        if (this._active === active)
        {
            return;
        }
        this._active = active;
        this._generation++;
        this._start();
    }

    /** Wait for this lane's current work to settle, including a replacement queued during a read. */
    async settled(): Promise<void>
    {
        while (this._running)
        {
            await this._running;
        }
    }

    /**
     * Explicitly retry one currently published message without refetching unchanged neighbors.
     * @param messageId Current message identity
     */
    retry(messageId: string): void
    {
        const message = this._messages.find(candidate => candidate.id === messageId);
        if (message)
        {
            this._delivered.delete(this._key(message));
            this._generation++;
            this._start();
        }
    }

    /**
     * Share the bounded host lane with visible previews loading subsequent chunks.
     * @param request Immutable document chunk requested by a preview
     */
    async read(request: TextRead): Promise<TextChunk>
    {
        // One pending read per published document, plus the sequential prefix reader.
        const capacity = this._messages.reduce(
            (count, message) => count + 1 + (message.details?.attachments.length ?? 0),
            1
        );
        if (this._queued >= capacity)
        {
            throw new Error("Conversation text read queue is full.");
        }
        this._queued++;
        const result = this._tail.then(async () =>
        {
            const current = this._messages.some(message =>
            {
                return [message.document, ...(message.details?.attachments.map(attachment => attachment.source) ?? [])]
                    .some(document =>
                    {
                        return document.id === request.documentId && document.revision === request.revision
                            && Number.isInteger(request.index) && request.index >= 0
                            && request.index < document.totalChunks;
                    });
            });
            if (!this._active || !current)
            {
                throw new Error("Conversation text read is no longer available.");
            }
            const chunk = await this._read(request);
            if (
                chunk.documentId !== request.documentId || chunk.revision !== request.revision
                || chunk.index !== request.index
            )
            {
                throw new Error("Text response changed its admitted document identity.");
            }
            return chunk;
        });
        this._tail = result.then(() =>
        {}, () =>
        {});
        try
        {
            return await result;
        }
        finally
        {
            this._queued--;
        }
    }

    private _start(): void
    {
        if (this._running || !this._active)
        {
            return;
        }
        this._running = this._drain().finally(() =>
        {
            this._running = null;
            // A publication can arrive after the drain returns but before this owner releases.
            if (this._active && this._messages.some(message => !this._delivered.has(this._key(message))))
            {
                this._start();
            }
        });
    }

    private async _drain(): Promise<void>
    {
        while (this._active)
        {
            const generation = this._generation;
            for (const message of this._messages)
            {
                if (!this._active || generation !== this._generation)
                {
                    break;
                }
                const key = this._key(message);
                if (this._delivered.has(key))
                {
                    continue;
                }
                const read = { documentId: message.document.id, revision: message.document.revision, index: 0 };
                let result: Error | TextChunk;
                let revoked = false;
                try
                {
                    result = await this.read(read);
                }
                catch (error)
                {
                    const failure = operationFailure(error, "textReadFailed");
                    revoked = failure.kind === "host" && failure.code === "textSourceChanged";
                    result = this._formatError(error);
                }
                if (this._active && generation === this._generation)
                {
                    if (revoked)
                    {
                        // Wait for fresh host authority; never spin on a rejected read.
                        this._retryOnPublication.add(key);
                        this._delivered.add(key);
                        continue;
                    }
                    this._delivered.add(key);
                    this._publish(message.id, result);
                }
            }
            if (generation === this._generation)
            {
                return;
            }
        }
    }

    private _key(message: ConversationMessage): string
    {
        return JSON.stringify([message.id, message.document.id, message.document.revision]);
    }
}
