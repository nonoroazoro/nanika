import type { ConversationEvent } from "../generated/ConversationEvent";
import type { ConversationInputSnapshot } from "../generated/ConversationInputSnapshot";
import type { ConversationMessage } from "../generated/ConversationMessage";
import type { ConversationPromptPart } from "../generated/ConversationPromptPart";
import type { ConversationView } from "../generated/ConversationView";

/**
 * One route-bound text control. Streaming publications never own its draft or composition state.
 * Create a new instance when the host route or conversation binding changes.
 */
export class ConversationDraft
{
    private readonly _listeners = new Set<() => void>();
    private _error = "";
    private _text = "";
    private _parts: ConversationPromptPart[] = [];
    private _historyParts: ConversationPromptPart[] = [];
    private _edit = 0;
    private _composing = false;
    private _pending: { edit: number; sequence: number; } | null = null;
    private _consumed = 0;
    private _history: readonly ConversationMessage[] | null = null;
    private _historyIndex = 0;
    private _historyDraft = "";
    private _recalling = false;
    private readonly _routeId: number;
    private readonly _binding: string;
    private readonly _controlId: string;

    constructor(
        routeId: number,
        binding: string,
        controlId: string
    )
    {
        this._routeId = routeId;
        this._binding = binding;
        this._controlId = controlId;
    }

    get error(): string
    {
        return this._error;
    }

    /**
     * Keep asynchronous attachment failures with their draft, including covered routes.
     * @param error User-visible failure, or an empty string to clear it
     */
    reportError(error: string): void
    {
        this._error = error;
        this._publish();
    }

    /**
     * Admit one attachment transaction against the owning draft, not a mounted editor snapshot.
     * @param files Validated local references
     * @param insert Apply at the still-mounted editor's captured caret, otherwise append to this draft
     */
    insertFiles(files: Array<Extract<ConversationPromptPart, { kind: "file"; }>>, insert?: () => void): void
    {
        if (!files.length)
        {
            return;
        }
        if (this._parts.filter(part => part.kind === "file").length + files.length > 16)
        {
            throw Object.assign(new Error("Attach up to 16 files per message."), {
                kind: "host" as const,
                code: "attachmentLimitExceeded" as const
            });
        }
        if (insert)
        {
            insert();
        }
        else
        {
            this.editParts([...this.parts, ...files]);
        }
    }

    get text(): string
    {
        return this._text;
    }

    get parts(): ConversationPromptPart[]
    {
        return this._parts.map(part => ({ ...part }));
    }

    get pending(): boolean
    {
        return this._pending !== null;
    }

    /**
     * Observe the owning draft across editor remounts and late asynchronous edits.
     * @param changed Refresh the mounted control from this draft
     */
    subscribe(changed: () => void): () => void
    {
        this._listeners.add(changed);
        changed();
        return () =>
        {
            this._listeners.delete(changed);
        };
    }

    /**
     * Record native edits, including changes that return to an earlier string value.
     * @param text Current input value
     */
    edit(text: string): void
    {
        this.editParts(text ? [{ kind: "text", text }] : []);
    }

    /**
     * Keep inline content ordered without interpreting provider syntax.
     * @param parts Current editor document
     */
    editParts(parts: readonly ConversationPromptPart[]): void
    {
        this._parts = parts.map(part => ({ ...part }));
        this._text = parts.map(part => (part.kind === "text" ? part.text : part.name)).join("");
        this._edit++;
        this._resetUnrecalledHistory();
        this._publish();
    }

    /**
     * Suppress submission while native IME composition owns the control.
     * @param active Whether composition is active
     */
    compose(active: boolean): void
    {
        this._composing = active;
        if (active)
        {
            // Composition may end before a pending read returns. It still revokes that edit.
            this._edit++;
            this._resetUnrecalledHistory();
        }
    }

    /**
     * Check history bounds before taking ownership of an arrow key.
     * @param direction Older (-1) or newer (1) input
     * @param messages Current conversation window
     */
    canRecall(direction: -1 | 1, messages: readonly ConversationMessage[]): boolean
    {
        if (this._composing)
        {
            return false;
        }
        if (this._recalling)
        {
            return true;
        }
        const history = this._history ?? messages.filter(message => message.role === "user");
        const index = this._history ? this._historyIndex : history.length;
        return direction < 0 ? index > 0 : index < history.length;
    }

    /**
     * Recall complete prompts lazily. Late reads cannot replace native edits or IME input.
     * The original draft survives browsing, including edits to recalled prompts.
     * @param direction Older (-1) or newer (1) input
     * @param messages Current conversation window
     * @param read Read one complete immutable message
     */
    async recall(
        direction: -1 | 1,
        messages: readonly ConversationMessage[],
        read: (message: ConversationMessage) => Promise<string>
    ): Promise<boolean>
    {
        if (this._recalling || !this.canRecall(direction, messages))
        {
            return false;
        }
        if (!this._history)
        {
            this._history = messages.filter(message => message.role === "user");
            this._historyIndex = this._history.length;
            this._historyDraft = this._text;
            this._historyParts = this.parts;
        }
        const index = this._historyIndex + direction;
        const edit = this._edit;
        this._recalling = true;
        try
        {
            const message = this._history[index];
            const text = message ? await read(message) : this._historyDraft;
            if (this._edit !== edit || this._composing)
            {
                return false;
            }
            this._text = text;
            this._parts = message ? [{ kind: "text", text }] : this._historyParts;
            this._edit++;
            this._historyIndex = index;
            if (index === this._history.length)
            {
                this._history = null;
                this._historyDraft = "";
                this._historyParts = [];
            }
            this._publish();
            return true;
        }
        catch (error)
        {
            if (this._edit === edit && !this._composing)
            {
                throw error;
            }
            return false;
        }
        finally
        {
            this._recalling = false;
        }
    }

    /**
     * Reserve a sequence above both host and local admission floors. Never retry automatically.
     * @param view Current publication
     * @param authority Current host input authority
     */
    submit(view: ConversationView, authority: ConversationInputSnapshot | undefined): ConversationEvent | null
    {
        if (
            this._composing || view.binding !== this._binding
            || authority?.routeId !== this._routeId || authority.binding !== this._binding
        )
        {
            return null;
        }
        const floor = authority.nextSubmission;
        if (floor === null || !Number.isInteger(floor) || floor < 1 || floor > 0xffffffff)
        {
            return null;
        }
        // A request rejected before host admission leaves its floor unchanged. Explicit resubmission
        // must use a fresh ID even then; reusing the old one could replay an unconfirmed request.
        const sequence = Math.max(floor, this._consumed + 1);
        if (sequence > 0xffffffff)
        {
            return null;
        }
        const input = [view.composer, view.rename].find(control => control?.id === this._controlId);
        const action = view.actions.find(candidate => candidate.id === input?.actionId);
        if (
            !input || !action?.enabled || action.confirmation_title || !this._text.trim()
            || (input === view.rename && this._parts.some(part => part.kind === "file"))
            || Array.from(this._text).length > input.maxChars
            || Array.from(this._text).some(character => /\p{Cc}/u.test(character) && !"\r\n\t".includes(character))
            || (input === view.rename && /[\r\n\t]/u.test(this._text))
        )
        {
            return null;
        }
        this._consumed = sequence;
        this._edit++;
        this._pending = { sequence, edit: this._edit };
        if (this._parts.some(part => part.kind === "file"))
        {
            return {
                kind: "promptSubmitted",
                binding: this._binding,
                control_id: input.id,
                submission_id: sequence,
                parts: this.parts
            };
        }
        return {
            kind: "textSubmitted",
            binding: this._binding,
            control_id: input.id,
            submission_id: sequence,
            text: this._text
        };
    }

    /**
     * Settle only a matching admission. Later edits and active composition retain ownership.
     * @param view Current publication after a correlated host response
     */
    update(view: ConversationView): void
    {
        const pending = this._pending;
        const operation = view.operation;
        if (
            view.binding !== this._binding || !pending || operation?.submissionId !== pending.sequence
            || operation.state.kind === "pending"
        )
        {
            return;
        }
        if (operation.state.kind !== "failed" && pending.edit === this._edit && !this._composing)
        {
            this._text = "";
            this._parts = [];
            this._edit++;
            this._publish();
        }
        if (operation.state.kind !== "failed")
        {
            this._history = null;
            this._historyDraft = "";
            this._historyParts = [];
        }
        this._pending = null;
    }

    /**
     * Preserve the draft on a failed RPC without reviving a locally consumed sequence.
     * @param sequence Submission whose dispatch failed
     */
    fail(sequence: number): void
    {
        if (this._pending?.sequence === sequence)
        {
            this._pending = null;
        }
    }

    private _publish(): void
    {
        for (const changed of this._listeners)
        {
            changed();
        }
    }

    private _resetUnrecalledHistory(): void
    {
        if (this._historyIndex === this._history?.length)
        {
            this._history = null;
            this._historyDraft = "";
            this._historyParts = [];
        }
    }
}
