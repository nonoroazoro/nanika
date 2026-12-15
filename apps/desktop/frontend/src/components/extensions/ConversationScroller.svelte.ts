import { tick } from "svelte";

import { duration } from "../motion/tokens";

import type { ConversationAnchor } from "./ConversationAnchor";
import type { ConversationScrollMode } from "./ConversationScrollMode";
import type { ConversationMessage } from "../../generated/ConversationMessage";

const MAX_SCROLLER_STATES = 16;

interface SavedScrollerState
{
    currentQuestion: string | null;
    scrollMode: ConversationScrollMode;
    scrollTop: number;
}

/**
 * Host viewport and transcript measurements read by {@link ConversationScroller}.
 */
export interface ConversationScrollHost
{
    anchors(): readonly ConversationAnchor[];
    messageById(id: string): ConversationMessage | undefined;
    messagesElement(): HTMLElement | undefined;
    motionAvailable(): boolean;
    root(): HTMLElement | undefined;
    viewport(): HTMLDivElement | null;
    virtualRows(): {
        destination(key: string): number | null;
        questionAt(inset?: number): string | null;
        scrollToOffset(top: number): void;
    } | undefined;
    visible(): boolean;
}

/**
 * Manages conversation transcript scroll ownership, question jump animation,
 * highlight timers, and bounded per-session scroll continuity.
 */
export class ConversationScroller
{
    scrollMode = $state<ConversationScrollMode>({ kind: "following" });
    hasLaterMessages = $state(false);
    currentQuestion = $state<string | null>(null);
    highlightedQuestion = $state<string | null>(null);
    composerHeight = $state(0);

    private readonly _host: ConversationScrollHost;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private readonly _history = new Map<string, SavedScrollerState>();
    private _activeKey = "";
    private _previousScrollTop = 0;
    private _jumpFrame = 0;
    private _scrollIntent = 0;
    private _highlightTimer: ReturnType<typeof setTimeout> | undefined;
    private _pendingRestore: { bindingKey: string; currentQuestion: string | null; scrollTop: number; } | null = null;
    private _disposed = false;

    /**
     * Create a scroller bound to host transcript and viewport accessors.
     * @param host Live DOM and transcript measurement callbacks
     */
    constructor(host: ConversationScrollHost)
    {
        this._host = host;
    }

    get followingLatest(): boolean
    {
        return this.scrollMode.kind === "following";
    }

    /**
     * Whether the jump-to-latest button should be shown.
     * Transient growth or spring catch-up while following must not flash the button.
     */
    get showJumpToLatest(): boolean
    {
        return !this.followingLatest && this.hasLaterMessages;
    }

    /**
     * Synchronize current question tracking and follow mode after a native scroll or resize event.
     */
    handleScroll(): void
    {
        const viewport = this._host.viewport();
        if (!viewport || !this._host.visible())
        {
            return;
        }
        const delta = viewport.scrollTop - this._previousScrollTop;
        this._previousScrollTop = viewport.scrollTop;
        const remaining = Math.max(0, viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop);
        this.hasLaterMessages = remaining > 2;
        // A clamped jump can leave the chosen question below the top reading edge.
        // Preserve that explicit selection until the viewport actually moves again.
        if (delta !== 0 || this.currentQuestion === null)
        {
            // Sweep the reading probe smoothly across the final visible reading area so
            // manual scrolling near the bottom steps through tail questions one by one.
            const visibleBottom = Math.max(32, viewport.clientHeight - Math.max(0, this.composerHeight - 24));
            const sweep = Math.max(0, visibleBottom - 32);
            const progress = sweep > 0 ? Math.max(0, Math.min(1, 1 - (remaining / sweep))) : 1;
            const inset = 32 + (progress * sweep);
            const virtualQuestion = this._host.virtualRows()?.questionAt(inset) ?? null;
            if (virtualQuestion !== null)
            {
                this.currentQuestion = virtualQuestion;
            }
            else
            {
                const edge = viewport.getBoundingClientRect().top + inset;
                const questions = Array.from(
                    this._host.messagesElement()?.querySelectorAll<HTMLElement>('article[data-role="user"]') ?? []
                );
                const matched = questions.findLast(question => question.getBoundingClientRect().top <= edge);
                this.currentQuestion = matched?.dataset.messageId
                    ?? questions[0]?.dataset.messageId
                    ?? (!this.hasLaterMessages ? this._host.anchors().at(-1)?.id ?? null : null);
            }
        }
        if (
            !this.hasLaterMessages && this.scrollMode.kind === "reading" && delta > 0
            && !viewport.closest(".scroll-area[data-dragging]")
        )
        {
            this.setScrollMode({ kind: "following" });
        }
    }

    /**
     * Switch scroll ownership atomically so stale animation frames cannot override newer intent.
     * @param mode Target scroll ownership mode
     */
    setScrollMode(mode: ConversationScrollMode): number
    {
        this._pendingRestore = null;
        cancelAnimationFrame(this._jumpFrame);
        this.scrollMode = mode;
        return ++this._scrollIntent;
    }

    /**
     * Consume any pending scroll displacement and transfer ownership away from automatic following.
     * @param towardBottom Whether the user gesture moved toward the bottom of the transcript
     */
    pauseFollowing(towardBottom = false): void
    {
        this._pendingRestore = null;
        // Consume any pending programmatic movement before handing ownership to user input.
        // Its delayed scroll event must not re-enable following after an upward wheel.
        this.handleScroll();
        const viewport = this._host.viewport();
        const atBottom = viewport && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 2;
        const nextKind = towardBottom && atBottom ? "following" : "reading";
        if (this.scrollMode.kind === nextKind)
        {
            return;
        }
        this.setScrollMode({ kind: nextKind });
    }

    /**
     * Smoothly scroll to the latest message and restore following ownership.
     */
    jumpToLatest(): void
    {
        const viewport = this._host.viewport();
        if (
            this._disposed || !viewport || !this._host.visible() || this.scrollMode.kind === "latest"
            || this.followingLatest
        )
        {
            return;
        }
        const intent = this.setScrollMode({ kind: "latest" });
        this._scrollToLatest(intent);
    }

    /**
     * Smoothly scroll to an indexed user prompt and temporarily highlight it.
     * @param id Target user message identifier
     */
    jumpToQuestion(id: string): void
    {
        const message = this._host.messageById(id);
        const owner = this._host.viewport();
        const virtualRows = this._host.virtualRows();
        if (!owner || !message || !virtualRows)
        {
            return;
        }
        const intent = this.setScrollMode({ kind: "question", id });
        clearTimeout(this._highlightTimer);
        if (this.highlightedQuestion !== id)
        {
            this.highlightedQuestion = null;
        }
        const key = `message:${message.document.id}`;
        const start = owner.scrollTop;
        const began = performance.now();
        const milliseconds = duration(owner, "--motion-selection");
        const step = (now: number): void =>
        {
            if (
                this._disposed || intent !== this._scrollIntent || this._host.viewport() !== owner
                || !this._host.visible()
            )
            {
                if (!this._host.visible() && intent === this._scrollIntent)
                {
                    this.setScrollMode({ kind: "reading" });
                }
                return;
            }
            const destination = this._host.virtualRows()?.destination(key);
            if (destination === null || destination === undefined)
            {
                this.setScrollMode({ kind: "reading" });
                return;
            }
            const progress = this._host.motionAvailable() && Math.abs(destination - start) > 1 && milliseconds > 0
                ? Math.max(0, Math.min(1, (now - began) / milliseconds))
                : 1;
            const nextTop = start + ((destination - start) * (1 - ((1 - progress) ** 3)));
            const rows = this._host.virtualRows();
            if (rows)
            {
                rows.scrollToOffset(nextTop);
            }
            else
            {
                owner.scrollTop = nextTop;
            }
            if (progress < 1)
            {
                this._jumpFrame = requestAnimationFrame(step);
            }
            else
            {
                this.highlightedQuestion = id;
                this._highlightTimer = setTimeout(() =>
                {
                    this.highlightedQuestion = null;
                }, 1200);
                this.handleScroll();
                this.currentQuestion = id;
            }
        };
        this._jumpFrame = requestAnimationFrame(step);
    }

    /**
     * Switch active session binding while saving and restoring bounded scroll continuity.
     * @param nextKey Composite `(routeId, binding)` session key
     */
    switchBinding(nextKey: string): void
    {
        if (nextKey === this._activeKey)
        {
            return;
        }
        const viewport = this._host.viewport();
        if (this._activeKey)
        {
            const savedMode = this.scrollMode.kind === "latest"
                ? { kind: "following" as const }
                : this.scrollMode;
            this._rememberState(this._activeKey, {
                scrollMode: savedMode,
                scrollTop: viewport?.scrollTop ?? this._previousScrollTop,
                currentQuestion: this.currentQuestion
            });
        }
        this._activeKey = nextKey;
        clearTimeout(this._highlightTimer);
        this.highlightedQuestion = null;
        const restored = this._restoreState(nextKey);
        if (restored)
        {
            this.setScrollMode(restored.scrollMode);
            this.currentQuestion = restored.currentQuestion;
            this._previousScrollTop = restored.scrollTop;
            this._pendingRestore = restored.scrollMode.kind === "following"
                ? null
                : {
                    bindingKey: nextKey,
                    currentQuestion: restored.currentQuestion,
                    scrollTop: restored.scrollTop
                };
            if (viewport)
            {
                viewport.scrollTop = restored.scrollMode.kind === "following"
                    ? Math.max(0, viewport.scrollHeight - viewport.clientHeight)
                    : restored.scrollTop;
                const remaining = Math.max(0, viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop);
                this.hasLaterMessages = remaining > 2;
            }
            else
            {
                this.hasLaterMessages = false;
            }
            return;
        }
        this._pendingRestore = null;
        this.setScrollMode({ kind: "following" });
        this.currentQuestion = null;
        this._previousScrollTop = 0;
        this.hasLaterMessages = false;
    }

    /**
     * Re-apply a saved reading offset once a switched session's transcript has hydrated.
     * @param bindingKey Composite `(routeId, binding)` session key
     * @param count Number of hydrated messages currently in the timeline
     */
    async applyPendingRestore(bindingKey: string, count: number): Promise<void>
    {
        const pending = this._pendingRestore;
        if (pending?.bindingKey !== bindingKey || count === 0)
        {
            return;
        }
        await tick();
        if (this._disposed || this._activeKey !== bindingKey || this._pendingRestore !== pending)
        {
            return;
        }
        this._pendingRestore = null;
        const viewport = this._host.viewport();
        if (!viewport)
        {
            return;
        }
        const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
        const restoredScrollTop = Math.max(0, Math.min(pending.scrollTop, maxScroll));
        viewport.scrollTop = restoredScrollTop;
        this._previousScrollTop = restoredScrollTop;
        this.currentQuestion = pending.currentQuestion;
        this.hasLaterMessages = Math.max(0, maxScroll - restoredScrollTop) > 2;
    }

    /**
     * Cancel running scroll animations and highlight timers when unmounted.
     */
    dispose(): void
    {
        this._disposed = true;
        this._pendingRestore = null;
        this._scrollIntent++;
        cancelAnimationFrame(this._jumpFrame);
        clearTimeout(this._highlightTimer);
    }

    private _scrollToLatest(intent: number): void
    {
        const owner = this._host.viewport();
        if (this._disposed || !owner)
        {
            this.setScrollMode({ kind: "reading" });
            return;
        }
        const start = owner.scrollTop;
        const began = performance.now();
        // A bounded duration makes distant jumps faster without a long scroll animation.
        const milliseconds = duration(owner, "--motion-selection");
        const step = (now: number): void =>
        {
            if (
                this._disposed || intent !== this._scrollIntent || this._host.viewport() !== owner
                || !this._host.visible()
            )
            {
                if (intent === this._scrollIntent)
                {
                    this.setScrollMode({ kind: "reading" });
                }
                return;
            }
            const destination = Math.max(0, owner.scrollHeight - owner.clientHeight);
            const progress = this._host.motionAvailable() && milliseconds > 0
                ? Math.max(0, Math.min(1, (now - began) / milliseconds))
                : 1;
            const nextTop = start + ((destination - start) * (1 - ((1 - progress) ** 3)));
            const rows = this._host.virtualRows();
            if (rows)
            {
                rows.scrollToOffset(nextTop);
            }
            else
            {
                owner.scrollTop = nextTop;
            }
            this.handleScroll();
            if (progress < 1)
            {
                this._jumpFrame = requestAnimationFrame(step);
            }
            else
            {
                this.setScrollMode({ kind: "following" });
                if (document.activeElement === this._host.root()?.querySelector(".latest-message"))
                {
                    owner.focus({ preventScroll: true });
                }
            }
        };
        this._jumpFrame = requestAnimationFrame(step);
    }

    private _rememberState(key: string, entry: SavedScrollerState): void
    {
        this._history.delete(key);
        this._history.set(key, entry);
        if (this._history.size > MAX_SCROLLER_STATES)
        {
            const oldest = this._history.keys().next();
            if (!oldest.done)
            {
                this._history.delete(oldest.value);
            }
        }
    }

    private _restoreState(key: string): SavedScrollerState | undefined
    {
        const entry = this._history.get(key);
        if (!entry)
        {
            return undefined;
        }
        this._history.delete(key);
        this._history.set(key, entry);
        return entry;
    }
}
