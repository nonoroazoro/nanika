/* Internal indexes are deliberately nonreactive; rows and anchors publish explicit changes. */
/* eslint-disable svelte/prefer-svelte-reactivity */
import { isConversationActivity } from "./conversation-activity";
import { VirtualCollection } from "../virtual/VirtualCollection";

import type { ConversationAnchor } from "./ConversationAnchor";
import type { ConversationRow } from "./ConversationRow";
import type { ConversationTurn } from "./ConversationTurn";
import type { TranscriptChange } from "../../bridge/TranscriptChange";
import type { ConversationMessage } from "../../generated/ConversationMessage";
import type { TranscriptEntry } from "../../generated/TranscriptEntry";

/**

 * Provider-ordered records and incremental renderer projections. No body text lives here.

 */
export class ConversationTimeline
{
    readonly rows = new VirtualCollection<ConversationRow>();
    readonly messages: ConversationMessage[] = [];
    anchors = $state<ConversationAnchor[]>([]);
    latest = $state.raw<ConversationTurn | null>(null);
    lastAssistant = $state<string | null>(null);
    private _working = false;
    private _current: ConversationTurn | undefined;
    private readonly _turns: ConversationTurn[] = [];
    private readonly _native = new Map<string, ConversationTurn>();
    private readonly _nativeId = new Map<ConversationTurn, string>();
    private readonly _owners = new Map<number, ConversationTurn>();
    private readonly _withinTurn = new Map<number, number>();
    private readonly _rowPositions = new Map<string, number>();
    private readonly _anchorPositions = new Map<number, number>();
    private readonly _entries: TranscriptEntry[] = [];

    apply(change: TranscriptChange): void
    {
        if (change.reset)
        {
            this.rows.replace(() =>
            {
                this._clear();
                this.apply({ ...change, reset: false });
            });
            return;
        }
        for (const entry of change.entries)
        {
            const previous = this.messages[entry.ordinal];
            this._entries[entry.ordinal] = entry;
            if (!previous)
            {
                this._append(entry);
                continue;
            }
            const owner = this._owners.get(entry.ordinal);
            const within = this._withinTurn.get(entry.ordinal);
            if (!owner || within === undefined)
            {
                throw new Error("Missing transcript owner");
            }
            const oldNative = previous.details?.turnId;
            const native = entry.message.details?.turnId;
            if (oldNative !== native)
            {
                if (!oldNative && native && !this._native.has(native))
                {
                    this._native.set(native, owner);
                    this._nativeId.set(owner, native);
                }
                else
                {
                    // A provider changed turn ownership, rather than just content.
                    // Reconstruct the grouping from authoritative ordinals in that case.
                    this._rebuild(change.entries);
                    return;
                }
            }
            if (this.lastAssistant === previous.id)
            {
                this.lastAssistant = entry.message.id;
            }
            this.messages[entry.ordinal] = entry.message;
            owner.messages[within] = entry.message;
            if (owner.beforeMessageId === previous.id)
            {
                owner.beforeMessageId = entry.message.id;
            }
            const anchor = this._anchorPositions.get(entry.ordinal);
            if (previous.role !== entry.message.role || previous.document.id !== entry.message.document.id)
            {
                this._rebuild(change.entries);
                return;
            }
            if (
                anchor !== undefined
                && (previous.id !== entry.message.id || this.anchors[anchor]?.text !== entry.preview)
            )
            {
                this.anchors[anchor] = { id: entry.message.id, text: entry.preview };
            }
            const key = `message:${previous.document.id}`;
            const position = this._rowPositions.get(key);
            if (!isConversationActivity(previous) && !isConversationActivity(entry.message) && position !== undefined)
            {
                this.rows.splice(position, 1, { key, kind: "message", turnId: owner.id, message: entry.message });
                if (previous.details?.turnDurationMs !== entry.message.details?.turnDurationMs)
                {
                    this._refresh(owner);
                }
            }
            else if (isConversationActivity(previous) !== isConversationActivity(entry.message))
            {
                this._rebuild(change.entries);
                return;
            }
            else
            {
                this._refresh(owner);
            }
        }
    }

    setWorking(working: boolean): void
    {
        if (this._working === working)
        {
            return;
        }
        this._working = working;
        const turn = this._turns.at(-1);
        if (turn)
        {
            this._refresh(turn);
        }
    }

    private _append(entry: TranscriptEntry): void
    {
        const message = entry.message;
        const native = message.details?.turnId;
        let turn = native ? this._native.get(native) : undefined;
        if (!turn)
        {
            if (
                !this._current || message.role === "user"
                || (native && this._nativeId.has(this._current) && this._nativeId.get(this._current) !== native)
            )
            {
                const previous = this._turns.at(-1);
                this._current = {
                    id: message.document.id,
                    beforeMessageId: null,
                    activity: [],
                    messages: [],
                    durationMs: null
                };
                this._turns.push(this._current);
                if (previous)
                {
                    this._refresh(previous);
                }
            }
            turn = this._current;
            if (native)
            {
                this._native.set(native, turn);
                this._nativeId.set(turn, native);
            }
        }
        this.messages[entry.ordinal] = message;
        if (message.role === "assistant")
        {
            this.lastAssistant = message.id;
        }
        this._owners.set(entry.ordinal, turn);
        this._withinTurn.set(entry.ordinal, turn.messages.length);
        turn.messages.push(message);
        if (message.role === "user")
        {
            this._anchorPositions.set(entry.ordinal, this.anchors.length);
            this.anchors.push({ id: message.id, text: entry.preview });
        }
        const firstOutput = message.role !== "user" && turn.beforeMessageId === null;
        if (firstOutput)
        {
            turn.beforeMessageId = message.id;
        }
        if (!isConversationActivity(message))
        {
            this._splice(this.rows.length, 0, {
                key: `message:${message.document.id}`,
                kind: "message",
                turnId: turn.id,
                message
            });
        }
        this._refresh(turn, firstOutput || turn.beforeMessageId === null);
    }

    private _refresh(turn: ConversationTurn, reposition = false): void
    {
        turn.activity = turn.messages.filter(message =>
        {
            return isConversationActivity(message)
                && (message.document.utf16Length > 0 || Boolean(message.details?.summary)
                    || Boolean(message.details?.attachments.length));
        });
        const nativeIds = new Set(turn.messages.map(message => message.details?.turnId).filter(Boolean));
        turn.durationMs = nativeIds.size <= 1
            ? turn.messages.find(message => message.details?.turnDurationMs != null)?.details?.turnDurationMs ?? null
            : null;
        if (turn === this._turns.at(-1))
        {
            this.latest = { ...turn };
        }
        const key = `activity:${turn.id}`;
        const position = this._rowPositions.get(key);
        const shown = turn.activity.length > 0 || (this._working && turn === this._turns.at(-1));
        if (!shown)
        {
            if (position !== undefined)
            {
                this._splice(position, 1);
            }
            return;
        }
        const row: ConversationRow = { key, kind: "activity", turn: { ...turn } };
        if (position !== undefined && !reposition)
        {
            this.rows.splice(position, 1, row);
            return;
        }
        if (position !== undefined)
        {
            this._splice(position, 1);
        }
        const first = turn.messages.find(message => message.id === turn.beforeMessageId);
        const destination = first ? this._rowPositions.get(`message:${first.document.id}`) : undefined;
        this._splice(destination ?? this.rows.length, 0, row);
    }

    private _splice(index: number, removed: number, ...rows: ConversationRow[]): void
    {
        for (const row of this.rows.slice(index, index + removed))
        {
            this._rowPositions.delete(row.key);
        }
        this.rows.splice(index, removed, ...rows);
        for (let position = index; position < this.rows.length; position++)
        {
            const row = this.rows.at(position);
            if (row)
            {
                this._rowPositions.set(row.key, position);
            }
        }
    }

    private _rebuild(updates: readonly TranscriptEntry[]): void
    {
        for (const entry of updates)
        {
            this._entries[entry.ordinal] = entry;
        }
        const entries = [...this._entries];
        this.rows.replace(() =>
        {
            this._clear();
            for (const entry of entries)
            {
                this._entries[entry.ordinal] = entry;
                this._append(entry);
            }
        });
    }

    private _clear(): void
    {
        this.rows.reset([]);
        this.messages.length = 0;
        this._entries.length = 0;
        this.anchors = [];
        this.latest = null;
        this.lastAssistant = null;
        this._current = undefined;
        this._turns.length = 0;
        this._native.clear();
        this._nativeId.clear();
        this._owners.clear();
        this._withinTurn.clear();
        this._rowPositions.clear();
        this._anchorPositions.clear();
    }
}
