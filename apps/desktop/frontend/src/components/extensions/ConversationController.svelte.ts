import { tick } from "svelte";
import { SvelteMap } from "svelte/reactivity";

import { ConversationTimeline } from "./ConversationTimeline.svelte";
import { ConversationTextWindow } from "../../bridge/ConversationTextWindow";
import { ConversationTranscript } from "../../bridge/ConversationTranscript";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import { localization } from "../../localization/state.svelte";
import { confirmActionInvocation } from "../../ui/action-confirmation";
import { isCompositionKey } from "../../ui/keyboard";

import type { ConversationRow } from "./ConversationRow";
import type { ConversationDraft } from "../../bridge/ConversationDraft";
import type { ConversationDraftStore } from "../../bridge/ConversationDraftStore";
import type { ConversationTextSnapshot } from "../../bridge/ConversationTextSnapshot";
import type { TranscriptChange } from "../../bridge/TranscriptChange";
import type { Action } from "../../generated/Action";
import type { ConversationEvent } from "../../generated/ConversationEvent";
import type { ConversationInputSnapshot } from "../../generated/ConversationInputSnapshot";
import type { ConversationMessage } from "../../generated/ConversationMessage";
import type { ConversationView } from "../../generated/ConversationView";
import type { SourceChunk } from "../../generated/SourceChunk";
import type { SourceRead } from "../../generated/SourceRead";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextPresentation } from "../../localization/TextPresentation";
import type { ViewInteraction } from "../../types/ViewInteraction";
import type { ComposerEditor } from "../composer/ComposerEditor";
import type { ComposerPart } from "../composer/ComposerPart";

const MAX_DISCLOSURE_STATES = 16;

/**
 * Saved disclosure state for one conversation activity record.
 */
export interface ActivityDisclosureState
{
    attention: boolean;
    open: boolean;
    working: boolean;
}

/**
 * Live props, DOM references, and callbacks required by {@link ConversationController}.
 */
export interface ConversationControllerHost
{
    authority(): ConversationInputSnapshot | undefined;
    composerInput(): ComposerEditor | undefined;
    draftStore(): ConversationDraftStore;
    jumpToLatest(): void;
    onEvent(event: ViewInteraction, options?: { priority?: boolean; }): Promise<number | null>;
    onSourceRead(read: SourceRead): Promise<SourceChunk>;
    onTranscriptHydrated?(bindingKey: string, count: number): void;
    presentation(): TextPresentation;
    renameButton(): HTMLButtonElement | undefined;
    revision(): number;
    root(): HTMLElement | undefined;
    routeId(): number;
    view(): ConversationView;
    visible(): boolean;
}

/**
 * Orchestrates conversation transcript streaming, indexed message lookup,
 * draft controllers, rename/stop/action lifecycle, and bounded session continuity.
 */
export class ConversationController
{
    readonly timeline = new ConversationTimeline();
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    readonly messagesById = new Map<string, ConversationMessage>();
    readonly visibleRanges = new SvelteMap<string, ConversationMessage[]>();
    readonly disclosures = new SvelteMap<string, ActivityDisclosureState>();
    readonly controllers = new SvelteMap<string, ConversationDraft>();
    readonly content = new SvelteMap<string, Error | TextChunk>();
    readonly displayed = new SvelteMap<string, ConversationTextSnapshot>();
    readonly drafts = new SvelteMap<string, string>();
    readonly transcript: ConversationTranscript;
    readonly lane: ConversationTextWindow;

    historyError = $state<string | null>(null);
    composerParts = $state.raw<ComposerPart[]>([]);
    composerError = $state("");
    renaming = $state(false);
    pendingRename = $state<number | null>(null);
    contextOpen = $state(false);
    completionIndex = $state(0);
    stopping = $state(false);
    pendingStop = $state<number | null>(null);

    /**
     * Flattened virtualized messages currently rendered across active ranges.
     */
    readonly visibleMessages = $derived([...this.visibleRanges.values()].flat());

    /**
     * Active text input descriptors belonging to the current conversation view.
     */
    readonly controls = $derived.by(() =>
    {
        const view = this._host.view();
        return [view.composer, ...(view.rename ? [view.rename] : [])];
    });

    /**
     * Primary action bound to the composer input control.
     */
    readonly composerAction = $derived.by(() =>
    {
        const view = this._host.view();
        return view.actions.find(action => action.id === view.composer.actionId);
    });

    /**
     * Actions unrelated to text input controls.
     */
    readonly otherActions = $derived.by(() =>
    {
        const controls = this.controls;
        return this._host.view().actions.filter(action => !controls.some(control => control.actionId === action.id));
    });

    /**
     * Active stop action when exposed by the conversation provider.
     */
    readonly stopAction = $derived(this.otherActions.find(action => action.role === "stop") ?? null);

    /**
     * Whether stopping an active turn is currently enabled and not already settling.
     */
    readonly canStop = $derived(Boolean(this.stopAction?.enabled) && !this.stopping);

    /**
     * Slash command completions matching the current whitespace-free composer prefix.
     */
    readonly commandCompletions = $derived.by(() =>
    {
        const composer = this._host.view().composer;
        const text = this.drafts.get(composer.id) ?? "";
        return text.length > 0 && !/\s/u.test(text)
            ? (composer.completions ?? []).filter(value => value.startsWith(text))
            : [];
    });

    /**
     * Localized failure message when the active view operation failed.
     */
    readonly operationErrorText = $derived.by(() =>
    {
        const state = this._host.view().operation?.state;
        return state?.kind === "failed"
            ? this._host.presentation().text(state.message, localization.locale)
            : null;
    });

    /**
     * Localized explanation when the composer or conversation is disabled.
     */
    readonly disabledReasonText = $derived.by(() =>
    {
        const reason = this._host.view().disabledReason;
        return reason ? this._host.presentation().text(reason, localization.locale) : null;
    });

    private readonly _host: ConversationControllerHost;
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private readonly _savedDisclosures = new Map<string, Array<[string, ActivityDisclosureState]>>();
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    private readonly _consumedByBinding = new Map<string, number>();
    private _bindingKey = "";
    private _consumed = 0;
    private _messageIdentities: Record<string, string> = {};
    private _disposed = false;

    /**
     * Create a controller bound to host conversation props and transport handlers.
     * @param host Live prop and host callback accessors
     */
    constructor(host: ConversationControllerHost)
    {
        this._host = host;
        this.transcript = new ConversationTranscript(
            async request => this._host.onSourceRead(request),
            (_next, failure, change) =>
            {
                if (change)
                {
                    this._applyTranscriptChange(change);
                }
                this.historyError = failure?.message ?? null;
            },
            failure =>
            {
                return failure instanceof Error
                    ? failure
                    : new Error(
                        operationErrorText(
                            operationFailure(failure, "textReadFailed"),
                            localization.locale,
                            value => localization.text(value)
                        )
                    );
            }
        );
        this.lane = new ConversationTextWindow(
            async request => this.transcript.text(request),
            (id, result) =>
            {
                const key = this._messageIdentities[id];
                if (!key)
                {
                    return;
                }
                this.content.set(key, result);
                const message = this.messagesById.get(id);
                if (
                    !(result instanceof Error) && message?.document.id === result.documentId
                    && message.document.revision === result.revision
                )
                {
                    this.displayed.set(this.displayKey(message.document.id), {
                        chunk: result,
                        document: message.document
                    });
                }
            },
            failure =>
            {
                return failure instanceof Error
                    ? failure
                    : new Error(
                        operationErrorText(
                            operationFailure(failure, "textReadFailed"),
                            localization.locale,
                            value => localization.text(value)
                        )
                    );
            }
        );
    }

    /**
     * Format the cache key used for rendered body snapshots in the active binding.
     * @param documentId Message document identifier
     */
    displayKey(documentId: string): string
    {
        return JSON.stringify([this._host.view().binding, documentId]);
    }

    /**
     * Update the active visible message slice for a viewport or nested activity container.
     * @param key Range bucket key (`"transcript"` or turn ID)
     * @param rows Visible virtual rows in that container
     */
    setVisibleRange(key: string, rows: ConversationRow[]): void
    {
        const rangeMessages = rows.flatMap(row =>
        {
            return row.kind === "message" ? [row.message] : [];
        });
        const previous = this.visibleRanges.get(key);
        if (!rangeMessages.length)
        {
            this.visibleRanges.delete(key);
            return;
        }
        if (
            previous?.length === rangeMessages.length
            && previous.every((message, index) => message === rangeMessages[index])
        )
        {
            return;
        }
        this.visibleRanges.set(key, rangeMessages);
    }

    /**
     * Record a user disclosure toggle for a turn's activity details.
     * @param turnId Turn identifier
     * @param working Whether the turn is actively streaming
     * @param attention Whether the turn has an interrupted item needing attention
     * @param open Next expansion state
     */
    setDisclosure(turnId: string, working: boolean, attention: boolean, open: boolean): void
    {
        this.disclosures.set(turnId, { attention, open, working });
    }

    /**
     * Reconcile per-session transient state and disclosure history when `(routeId, binding)` changes.
     */
    syncBinding(): boolean
    {
        const nextKey = `${this._host.routeId()}:${this._host.view().binding}`;
        if (nextKey === this._bindingKey)
        {
            return false;
        }
        if (this._bindingKey)
        {
            _rememberLru(this._savedDisclosures, this._bindingKey, Array.from(this.disclosures.entries()));
            if (this._consumed > 0)
            {
                _rememberLru(this._consumedByBinding, this._bindingKey, this._consumed);
            }
        }
        this._bindingKey = nextKey;
        this.disclosures.clear();
        const restored = _restoreLru(this._savedDisclosures, nextKey);
        if (restored)
        {
            for (const [id, entry] of restored)
            {
                this.disclosures.set(id, entry);
            }
        }
        this.visibleRanges.clear();
        this._messageIdentities = {};
        this.content.clear();
        this.displayed.clear();
        this.historyError = null;
        this.composerError = "";
        this.renaming = false;
        this.pendingRename = null;
        this.stopping = false;
        this.pendingStop = null;
        this.contextOpen = false;
        this.completionIndex = 0;
        this._consumed = _restoreLru(this._consumedByBinding, nextKey) ?? 0;
        this.syncDraftControls();
        this.composerParts = this.controllers.get(this._host.view().composer.id)?.parts ?? [];
        return true;
    }

    /**
     * Reconcile stop action availability and failed stop operations for the active binding.
     */
    syncStopState(): void
    {
        const view = this._host.view();
        if (!this.stopAction?.enabled)
        {
            this.stopping = false;
            this.pendingStop = null;
            return;
        }
        if (
            this.pendingStop !== null && view.operation?.submissionId === this.pendingStop
            && view.operation.state.kind === "failed"
        )
        {
            this.stopping = false;
            this.pendingStop = null;
        }
    }

    /**
     * Prune offscreen document snapshots and schedule visible body reads.
     * @param visible Currently mounted message list
     * @param prioritizeEnd Whether to load newest visible messages first
     */
    syncVisibleMessages(visible: ConversationMessage[], prioritizeEnd = false): void
    {
        this._messageIdentities = Object.fromEntries(
            visible.map(
                message => [message.id, JSON.stringify([message.id, message.document.id, message.document.revision])]
            )
        );
        // eslint-disable-next-line svelte/prefer-svelte-reactivity
        const displayKeys = new Set(visible.map(message => this.displayKey(message.document.id)));
        for (const key of this.displayed.keys())
        {
            if (!displayKeys.has(key))
            {
                this.displayed.delete(key);
            }
        }
        // eslint-disable-next-line svelte/prefer-svelte-reactivity
        const currentKeys = new Set(Object.values(this._messageIdentities));
        for (const key of this.content.keys())
        {
            if (!currentKeys.has(key))
            {
                this.content.delete(key);
            }
        }
        this.lane.replace(prioritizeEnd ? [...visible].reverse() : visible);
    }

    /**
     * Synchronize host-retained draft controllers with the active controls in the view.
     */
    syncDraftControls(): void
    {
        const retained = this._host.draftStore().controls(this._host.routeId(), this._host.view());
        for (const id of this.controllers.keys())
        {
            if (!retained.has(id))
            {
                this.controllers.delete(id);
            }
        }
        for (const [id, controller] of retained)
        {
            this.controllers.set(id, controller);
            if (this.drafts.get(id) !== controller.text)
            {
                this.drafts.set(id, controller.text);
            }
        }
        for (const id of this.drafts.keys())
        {
            if (!this.controllers.has(id))
            {
                this.drafts.delete(id);
            }
        }
    }

    /**
     * Complete title rename automatically once its submitted operation finishes.
     */
    syncPendingRename(): void
    {
        const view = this._host.view();
        if (
            this.pendingRename !== null && view.operation?.submissionId === this.pendingRename
            && view.operation.state.kind === "completed"
        )
        {
            if (
                this._host.visible()
                && this._host.root()?.querySelector(".rename-row")?.contains(document.activeElement)
            )
            {
                this._host.renameButton()?.focus({ preventScroll: true });
            }
            this.renaming = false;
            this.pendingRename = null;
        }
    }

    /**
     * Look up or attach the retained draft controller for a published control identifier.
     * @param id Control identifier (`view.composer.id` or `view.rename.id`)
     */
    controllerFor(id: string): ConversationDraft
    {
        let controller = this.controllers.get(id);
        if (!controller)
        {
            controller = this._host.draftStore().controls(this._host.routeId(), this._host.view()).get(id);
            if (!controller)
            {
                throw new Error("Conversation control is not published.");
            }
            this.controllers.set(id, controller);
        }
        return controller;
    }

    /**
     * Return the active conversation input authority with monotonic submission consumption.
     */
    authority(): ConversationInputSnapshot | undefined
    {
        const authority = this._host.authority();
        const view = this._host.view();
        if (
            authority?.nextSubmission === null || authority?.nextSubmission === undefined
            || authority.routeId !== this._host.routeId() || authority.binding !== view.binding
        )
        {
            return undefined;
        }
        const next = Math.max(authority.nextSubmission, this._consumed + 1);
        return { ...authority, nextSubmission: next <= 0xffffffff ? next : null };
    }

    /**
     * Update a plain-text control draft value such as the conversation rename input.
     * @param id Control identifier
     * @param value Updated text
     */
    editControl(id: string, value: string): void
    {
        this.controllerFor(id).edit(value);
        this.drafts.set(id, value);
    }

    /**
     * Update structured composer parts after clearing stale history recall diagnostics.
     * @param parts Updated rich composer parts
     */
    editComposerParts(parts: ComposerPart[]): void
    {
        this.historyError = null;
        this.controllerFor(this._host.view().composer.id).editParts(parts);
    }

    /**
     * Apply a command completion suggestion directly into the composer.
     * @param value Selected command prefix string
     */
    completeCommand(value: string): void
    {
        const id = this._host.view().composer.id;
        const owner = this.controllerFor(id);
        owner.edit(value);
        this.drafts.set(id, value);
        this.completionIndex = 0;
        this.composerParts = owner.parts;
        const input = this._host.composerInput();
        input?.setParts(this.composerParts);
        input?.focus();
        input?.selectEnd();
    }

    /**
     * Send one conversation event to the host runtime while tracking consumed submission IDs.
     * @param event Conversation interaction payload
     * @param options Optional priority override for urgent controls such as Stop
     */
    async send(event: ConversationEvent, options?: { priority?: boolean; }): Promise<number | null>
    {
        if ("submission_id" in event)
        {
            this._consumed = event.submission_id;
        }
        return await this._host.onEvent({ kind: "conversation", event }, options);
    }

    /**
     * Submit the active draft for a composer or rename control.
     * @param id Control identifier
     */
    async submit(id: string): Promise<void>
    {
        const view = this._host.view();
        const routeId = this._host.routeId();
        const binding = view.binding;
        const controller = this.controllerFor(id);
        const event = controller.submit(view, this.authority());
        if (event?.kind !== "textSubmitted" && event?.kind !== "promptSubmitted")
        {
            return;
        }
        if (id === view.rename?.id)
        {
            this.pendingRename = event.submission_id;
        }
        const submission = await this.send(event);
        if (this._disposed || this._host.routeId() !== routeId || this._host.view().binding !== binding)
        {
            return;
        }
        if (submission === null)
        {
            controller.fail(event.submission_id);
        }
        else if (id === view.composer.id)
        {
            // A newly accepted prompt owns its own turn even if a prior stop was still settling.
            this.stopping = false;
            this.pendingStop = null;
            this._host.jumpToLatest();
        }
    }

    /**
     * Submit an option selection for one conversation status-bar selector.
     * @param controlId Selector control identifier
     * @param value Chosen option value
     */
    async choose(controlId: string, value: string): Promise<void>
    {
        const sequence = this.authority()?.nextSubmission;
        if (!sequence)
        {
            return;
        }
        await this.send({
            kind: "optionSelected",
            binding: this._host.view().binding,
            control_id: controlId,
            submission_id: sequence,
            value
        });
    }

    /**
     * Invoke a published conversation header or onboarding action with confirmation when declared.
     * @param action Target action metadata
     * @param options Optional priority override
     */
    async invokeAction(action: Action, options?: { priority?: boolean; }): Promise<number | null>
    {
        if (!action.enabled)
        {
            return null;
        }
        const view = this._host.view();
        const admittedRevision = this._host.revision();
        const decision = action.confirmation_title
            ? await confirmActionInvocation({
                action,
                confirmationTitle: action.confirmation_title,
                presentation: this._host.presentation(),
                locale: () => localization.locale,
                authorize: () =>
                    !this._disposed && this._host.view().actions.includes(action)
                    && this._host.revision() === admittedRevision
            })
            : null;
        const confirmed = action.confirmation_title ? decision?.invocation ?? null : "explicit";
        if (!confirmed)
        {
            return null;
        }
        const sequence = this.authority()?.nextSubmission;
        if (!sequence)
        {
            return null;
        }
        const receipt = await this.send({
            kind: "actionInvoked",
            binding: view.binding,
            submission_id: sequence,
            action_id: action.id,
            invocation: confirmed
        }, options);
        return receipt === null ? null : sequence;
    }

    /**
     * Request priority cancellation of the active turn using the declared stop action.
     */
    async stop(): Promise<void>
    {
        const action = this.stopAction;
        if (!action?.enabled || this.stopping)
        {
            return;
        }
        const routeId = this._host.routeId();
        const binding = this._host.view().binding;
        this.stopping = true;
        this.pendingStop = null;
        const submission = await this.invokeAction(action, { priority: true });
        if (this._disposed || this._host.routeId() !== routeId || this._host.view().binding !== binding)
        {
            return;
        }
        if (submission === null)
        {
            this.stopping = false;
            return;
        }
        if (this.stopAction?.enabled)
        {
            this.pendingStop = submission;
        }
        else
        {
            this.stopping = false;
        }
    }

    /**
     * Toggle inline conversation title editing and manage input/button focus restoration.
     */
    async toggleRename(): Promise<void>
    {
        this.renaming = !this.renaming;
        const view = this._host.view();
        if (this.renaming)
        {
            if (view.rename)
            {
                const title = this._host.presentation().text(view.title, localization.locale);
                this.editControl(view.rename.id, title);
            }
            await tick();
            const input = this._host.root()?.querySelector<HTMLInputElement>(".rename-row input");
            input?.focus({ preventScroll: true });
            input?.select();
            return;
        }
        await tick();
        this._host.renameButton()?.focus({ preventScroll: true });
    }

    /**
     * Handle vertical arrow prompt history recall inside an unfocused-multiline plain composer.
     * @param event Keydown event from the composer editor
     */
    recallInput(event: KeyboardEvent): void
    {
        if (
            event.defaultPrevented || isCompositionKey(event) || event.altKey || event.ctrlKey || event.metaKey
            || event.shiftKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")
        )
        {
            return;
        }
        const input = this._host.composerInput();
        if (!input || input.parts.some(part => part.kind === "file") || input.selectionStart !== input.selectionEnd)
        {
            return;
        }
        const direction = event.key === "ArrowUp" ? -1 : 1;
        const multiline = input.value.includes("\n")
            || input.element.scrollHeight > parseFloat(getComputedStyle(input.element).lineHeight) + 2;
        // Wrapped and multiline inputs keep native vertical navigation until the text boundary.
        if (multiline && input.selectionStart !== (direction < 0 ? 0 : input.value.length))
        {
            return;
        }
        const controller = this.controllerFor(this._host.view().composer.id);
        if (controller.canRecall(direction, this.timeline.messages))
        {
            event.preventDefault();
            void this._recall(controller, direction, input);
        }
    }

    /**
     * Release streaming windows and composition guards on component unmount.
     */
    dispose(): void
    {
        this._disposed = true;
        this.lane.setActive(false);
        this.transcript.setActive(false);
        // Unmounting can omit compositionend. A remounted native control starts a new composition.
        for (const controller of this.controllers.values())
        {
            controller.compose(false);
        }
    }

    private _applyTranscriptChange(change: TranscriptChange): void
    {
        if (change.reset)
        {
            this.timeline.apply(change);
            this.messagesById.clear();
            for (const message of this.timeline.messages)
            {
                this.messagesById.set(message.id, message);
            }
        }
        else
        {
            for (const entry of change.entries)
            {
                const previous = this.timeline.messages[entry.ordinal];
                if (previous)
                {
                    this.messagesById.delete(previous.id);
                }
            }
            this.timeline.apply(change);
            for (const entry of change.entries)
            {
                this.messagesById.set(entry.message.id, entry.message);
            }
        }
        if (change.reset || change.entries.length > 0)
        {
            const bindingKey = this._bindingKey || `${this._host.routeId()}:${this._host.view().binding}`;
            this._host.onTranscriptHydrated?.(bindingKey, this.timeline.messages.length);
        }
    }

    private async _recall(controller: ConversationDraft, direction: -1 | 1, input: ComposerEditor): Promise<void>
    {
        this.historyError = null;
        const controlId = this._host.view().composer.id;
        try
        {
            if (await controller.recall(direction, this.timeline.messages, async msg => this._readPrompt(msg)))
            {
                if (!input.element.isConnected || this.controllers.get(controlId) !== controller)
                {
                    return;
                }
                this.drafts.set(controlId, controller.text);
                this.composerParts = controller.parts;
                await tick();
                if (document.activeElement === input.element && input.value === controller.text)
                {
                    input.selectEnd();
                }
            }
        }
        catch (failure)
        {
            if (input.element.isConnected && this.controllers.get(controlId) === controller)
            {
                this.historyError = operationErrorText(
                    operationFailure(failure, "textReadFailed"),
                    localization.locale,
                    value => localization.text(value)
                );
            }
        }
    }

    private async _readPrompt(message: ConversationMessage): Promise<string>
    {
        const document = message.document;
        const maxChars = this._host.view().composer.maxChars;
        if (document.utf16Length > maxChars * 2)
        {
            throw new Error("Historical input exceeds the composer limit.");
        }
        let text = "";
        for (let index = 0; index < document.totalChunks; index++)
        {
            const cached = index === 0
                ? this.content.get(JSON.stringify([message.id, document.id, document.revision]))
                : undefined;
            const chunk = cached && !(cached instanceof Error)
                ? cached
                : await this.transcript.text({ documentId: document.id, revision: document.revision, index });
            text += chunk.value;
            if (text.length > document.utf16Length)
            {
                throw new Error("Historical input changed its admitted length.");
            }
        }
        if (text.length !== document.utf16Length || Array.from(text).length > maxChars)
        {
            throw new Error("Historical input is incomplete or exceeds the composer limit.");
        }
        return text;
    }
}

function _rememberLru<V>(cache: Map<string, V>, key: string, value: V): void
{
    cache.delete(key);
    cache.set(key, value);
    if (cache.size > MAX_DISCLOSURE_STATES)
    {
        const oldest = cache.keys().next();
        if (!oldest.done)
        {
            cache.delete(oldest.value);
        }
    }
}

function _restoreLru<V>(cache: Map<string, V>, key: string): V | undefined
{
    const entry = cache.get(key);
    if (entry === undefined)
    {
        return undefined;
    }
    cache.delete(key);
    cache.set(key, entry);
    return entry;
}
