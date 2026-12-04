<script lang="ts">
import type { ConversationScrollMode } from "./ConversationScrollMode";
import CopyButton from "../ui/CopyButton.svelte";
import ConversationRows from "./ConversationRows.svelte";
import { ConversationTranscript } from "../../bridge/ConversationTranscript";
import { ConversationTimeline } from "./ConversationTimeline.svelte";
import type { SourceRead } from "../../generated/SourceRead";
import type { SourceChunk } from "../../generated/SourceChunk";
import type { ConversationRow } from "./ConversationRow";
import Composer from "../composer/Composer.svelte";
import type { ComposerEditor } from "../composer/ComposerEditor";
import type { ComposerPart } from "../composer/ComposerPart";
import type { ComposerDropEvent } from "../../generated/ComposerDropEvent";
import ConversationAttachment from "./ConversationAttachment.svelte";
import ConversationMessageActions from "./ConversationMessageActions.svelte";
import ConversationNavigation from "./ConversationNavigation.svelte";
import PlusIcon from "../icons/PlusIcon.svelte";
import ArrowRightIcon from "../icons/ArrowRightIcon.svelte";
import ArrowDownIcon from "../icons/ArrowDownIcon.svelte";
import { motionAvailability } from "../motion/policy";
import { duration } from "../motion/tokens";
import { cubicOut } from "svelte/easing";
import { fade, slide } from "svelte/transition";
import ScanProgress from "../ui/ScanProgress.svelte";
import { onDestroy, tick, untrack } from "svelte";
import { LinkPreview } from "bits-ui";
import { createAttachmentKey } from "svelte/attachments";
import { popupMotion } from "../ui/popup-motion";
import { SvelteMap } from "svelte/reactivity";
import type { ConversationDraft } from "../../bridge/ConversationDraft";
import type { ConversationDraftStore } from "../../bridge/ConversationDraftStore";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import { ConversationTextWindow } from "../../bridge/ConversationTextWindow";
import type { ConversationView } from "../../generated/ConversationView";
import type { ConversationInputSnapshot } from "../../generated/ConversationInputSnapshot";
import type { ConversationEvent } from "../../generated/ConversationEvent";
import type { ConversationMessage } from "../../generated/ConversationMessage";
import type { Action } from "../../generated/Action";
import type { ConversationTextSnapshot } from "../../bridge/ConversationTextSnapshot";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextPresentation } from "../../localization/TextPresentation";
import type { ViewInteraction } from "../../types/ViewInteraction";
import { localization } from "../../localization/state.svelte";
import { uiActivity } from "../../ui/activity";
import { confirmAction } from "../../ui/confirmation";
import { isCompositionKey } from "../../ui/keyboard";
import Button from "../ui/Button.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import TextPreview from "./TextPreview.svelte";
import MarkdownBody from "./MarkdownBody.svelte";
import ActionSymbol from "./ActionSymbol.svelte";
import ConversationActivity from "./ConversationActivity.svelte";
import type { ConversationTurn } from "./ConversationTurn";
import { isConversationActivity } from "./conversation-activity";
import MessageCircleIcon from "../icons/MessageCircleIcon.svelte";
import Select from "../ui/Select.svelte";
import PencilIcon from "../icons/PencilIcon.svelte";
import LockKeyholeIcon from "../icons/LockKeyholeIcon.svelte";
import BackButton from "../ui/BackButton.svelte";
import InfoIcon from "../icons/InfoIcon.svelte";

const {
    view,
    routeId,
    revision,
    authority,
    draftStore,
    presentation,
    scope,
    busy,
    error,
    onEvent,
    onSourceRead,
    onPickFiles,
    onListenDrop,
    onBack
}: {
    view: ConversationView;
    routeId: number;
    revision: number;
    authority: ConversationInputSnapshot | undefined;
    draftStore: ConversationDraftStore;
    presentation: TextPresentation;
    scope: string;
    busy: boolean;
    error: string | null;
    onEvent: (event: ViewInteraction) => Promise<number | null>;
    onSourceRead: (read: SourceRead) => Promise<SourceChunk>;
    onPickFiles: () => Promise<Array<Extract<ComposerPart, { kind: "file"; }>>>;
    onListenDrop: (listener: (event: ComposerDropEvent) => void) => () => void;
    onBack: () => void;
} = $props();
const permissionId = $props.id();
const timeline = new ConversationTimeline();
const messages = timeline.messages;
const visibleRanges = new SvelteMap<string, ConversationMessage[]>();
const visibleMessages = $derived([...visibleRanges.values()].flat());
function _visibleRange(key: string, rows: ConversationRow[]): void
{
    const rangeMessages = rows.flatMap(row => row.kind === "message" ? [row.message] : []);
    const previous = visibleRanges.get(key);
    if (!rangeMessages.length)
    {
        visibleRanges.delete(key);
        return;
    }
    if (
        previous?.length === rangeMessages.length
        && previous.every((message, index) => message === rangeMessages[index])
    )
    {
        return;
    }
    visibleRanges.set(key, rangeMessages);
}
let virtualRows = $state<ConversationRows>();
let historyError = $state<string | null>(null);
const disclosures = new SvelteMap<string, { working: boolean; attention: boolean; open: boolean; }>();
const transcript = new ConversationTranscript(request => onSourceRead(request), (_next, failure, change) =>
{
    if (change)
    {
        timeline.apply(change);
        if (change.reset)
        {
            disclosures.clear();
        }
    }
    historyError = failure?.message ?? null;
}, failure =>
    failure instanceof Error
        ? failure
        : new Error(operationErrorText(
            operationFailure(failure, "textReadFailed"),
            localization.locale,
            value => localization.text(value)
        )));
$effect(() =>
{
    const source = view.transcript;
    untrack(() => transcript.replace(source));
});
$effect(() =>
{
    const active = $uiActivity.visible;
    untrack(() => transcript.setActive(active));
});

$effect(() =>
{
    const active = view.working;
    untrack(() => timeline.setWorking(active));
});
const motionAvailable = motionAvailability();
const popupKey = createAttachmentKey();
let contextOpen = $state(false);
let root = $state<HTMLElement>();
let focusPending = true;
let focusedComposer: ComposerEditor | undefined;
let wasLoading = false;
let composerInput = $state<ComposerEditor>();
let composerParts = $state.raw<ComposerPart[]>([]);
let renameButton = $state<HTMLButtonElement>();
let renaming = $state(false);
let pendingRename = $state<number | null>(null);
let viewport = $state<HTMLDivElement | null>(null);
let composerHeight = $state(0);
let messagesElement = $state<HTMLDivElement>();
let scrollMode = $state<ConversationScrollMode>({ kind: "following" });
const followingLatest = $derived(scrollMode.kind === "following");
let hasLaterMessages = $state(false);
let currentQuestion = $state<string | null>(null);

let scrollBinding = "";
let previousScrollTop = 0;
let highlightedQuestion = $state<string | null>(null);
let jumpFrame = 0;
let scrollIntent = 0;
let highlightTimer: ReturnType<typeof setTimeout> | undefined;
let content = $state.raw<Record<string, TextChunk | Error>>({});
let displayed = $state.raw<Record<string, ConversationTextSnapshot>>({});
const anchors = $derived(timeline.anchors);
let drafts = $state.raw<Record<string, string>>({});
let consumed = 0;
let messageIdentities: Record<string, string> = {};
const controllers = new SvelteMap<string, ConversationDraft>();
const lane = new ConversationTextWindow(request => transcript.text(request), (id, result) =>
{
    const key = messageIdentities[id];
    if (key)
    {
        content = { ...content, [key]: result };
        const message = messages.find(candidate => candidate.id === id);
        if (
            !(result instanceof Error) && message && message.document.id === result.documentId
            && message.document.revision === result.revision
        )
        {
            displayed = {
                ...displayed,
                [_displayKey(message.document.id)]: { chunk: result, document: message.document }
            };
        }
    }
}, failure =>
    failure instanceof Error ? failure : new Error(operationErrorText(
        operationFailure(failure, "textReadFailed"),
        localization.locale,
        value => localization.text(value)
    )));
const controls = $derived([view.composer, ...(view.rename ? [view.rename] : [])]);
const working = $derived(view.working);
let completionIndex = $state(0);
const commandCompletions = $derived.by(() =>
{
    const text = drafts[view.composer.id] ?? "";
    return text.length > 0 && !/\s/u.test(text)
        ? (view.composer.completions ?? []).filter(value => value.startsWith(text))
        : [];
});
$effect(() =>
{
    if (completionIndex >= commandCompletions.length)
    {
        completionIndex = 0;
    }
});
function _latestTransition(
    element: Element
): { duration: number; easing: (t: number) => number; css: (t: number) => string; }
{
    return {
        duration: $motionAvailable ? duration(element, "--motion-enter") : 0,
        easing: cubicOut,
        css: t => `opacity: ${t}; transform: translateY(${(1 - t) * 6}px) scale(${0.92 + 0.08 * t});`
    };
}
function _completeCommand(value: string): void
{
    _controller(view.composer.id).edit(value);
    drafts = { ...drafts, [view.composer.id]: value };
    completionIndex = 0;
    composerParts = _controller(view.composer.id).parts;
    composerInput?.setParts(composerParts);
    composerInput?.focus();
    composerInput?.selectEnd();
}

let composerError = $state("");

const otherActions = $derived(
    view.actions.filter(action => !controls.some(control => control.actionId === action.id))
);
const stopAction = $derived(otherActions.find(action => action.icon === "square") ?? null);
let stopping = $state(false);
let pendingStop = $state<number | null>(null);
let stopScope = "";
const canStop = $derived(Boolean(stopAction?.enabled) && !stopping);

$effect(() =>
{
    const scopeKey = `${routeId}:${view.binding}`;
    if (scopeKey !== stopScope)
    {
        stopScope = scopeKey;
        stopping = false;
        pendingStop = null;
    }
    if (!stopAction?.enabled)
    {
        stopping = false;
        pendingStop = null;
        return;
    }
    if (
        pendingStop !== null && view.operation?.submissionId === pendingStop
        && view.operation.state.kind === "failed"
    )
    {
        stopping = false;
        pendingStop = null;
    }
});

$effect(() =>
{
    if (!$uiActivity.visible || !$uiActivity.focused)
    {
        contextOpen = false;
    }
});

$effect(() =>
{
    const active = $uiActivity.visible && $uiActivity.focused;
    const composer = composerInput;
    const loading = !!view.loading;
    const finishedLoading = wasLoading && !loading;
    wasLoading = loading;
    if (!active)
    {
        focusPending = true;
    }
    else if (composer)
    {
        untrack(() =>
        {
            const focusVacant = document.activeElement === document.body || document.activeElement === root;
            if (focusPending || composer !== focusedComposer || finishedLoading && focusVacant)
            {
                // A new editing surface restores typing after conversation creation or switching.
                // Loading completion only repairs unowned focus.
                // Never move focus away from a control the user chose while loading.
                composer.focus();
                focusedComposer = composer;
                focusPending = false;
            }
        });
    }
});

// Follow layout changes until an explicit reading gesture interrupts it. Native scroll anchoring
// and text-window replacement can also decrease scrollTop, so scroll events alone are not intent.
$effect(() =>
{
    if (!$uiActivity.visible || !viewport || !messagesElement)
    {
        return;
    }
    const owner = viewport;
    let frame = 0;
    const observer = new ResizeObserver(() =>
    {
        // VirtualList owns bottom following and measurement compensation.
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(_scrollTranscript);
    });
    observer.observe(owner);
    observer.observe(messagesElement, { box: "border-box" });
    return () =>
    {
        observer.disconnect();
        cancelAnimationFrame(frame);
    };
});
$effect(() =>
{
    const binding = view.binding;
    untrack(() =>
    {
        if (binding !== scrollBinding)
        {
            scrollBinding = binding;
            _setScrollMode({ kind: "following" });
            clearTimeout(highlightTimer);
            highlightedQuestion = null;
            previousScrollTop = 0;
        }
    });
});

$effect(() =>
{
    lane.setActive($uiActivity.visible);
});
$effect(() =>
{
    const visible = visibleMessages;
    untrack(() =>
    {
        messageIdentities = Object.fromEntries(
            visible.map(
                message => [message.id, JSON.stringify([message.id, message.document.id, message.document.revision])]
            )
        );
        const displayKeys = new Set(visible.map(message => _displayKey(message.document.id)));
        if (Object.keys(displayed).some(key => !displayKeys.has(key)))
        {
            displayed = Object.fromEntries(Object.entries(displayed).filter(([key]) => displayKeys.has(key)));
        }
        const currentKeys = new Set(Object.values(messageIdentities));
        if (Object.keys(content).some(key => !currentKeys.has(key)))
        {
            content = Object.fromEntries(Object.entries(content).filter(([key]) => currentKeys.has(key)));
        }
        lane.replace(visible);
    });
});
$effect(() =>
{
    const publication = view;
    untrack(() =>
    {
        const retained = draftStore.controls(routeId, publication);
        for (const id of controllers.keys())
        {
            if (!retained.has(id))
            {
                controllers.delete(id);
            }
        }
        for (const [id, controller] of retained)
        {
            controllers.set(id, controller);
            if (drafts[id] !== controller.text)
            {
                drafts = { ...drafts, [id]: controller.text };
            }
        }
        drafts = Object.fromEntries(Object.entries(drafts).filter(([id]) => controllers.has(id)));
    });
});
$effect(() =>
{
    const id = view.composer.id;
    const owner = controllers.get(id);
    return untrack(() =>
        owner?.subscribe(() =>
        {
            composerParts = owner.parts;
            composerError = owner.error;
            drafts = { ...drafts, [id]: owner.text };
        })
    );
});
$effect(() =>
{
    if (
        pendingRename !== null && view.operation?.submissionId === pendingRename
        && view.operation.state.kind === "completed"
    )
    {
        if ($uiActivity.visible && root?.querySelector(".rename-row")?.contains(document.activeElement))
        {
            renameButton?.focus({ preventScroll: true });
        }
        renaming = false;
        pendingRename = null;
    }
});
let disposed = false;
onDestroy(() =>
{
    disposed = true;
    scrollIntent++;
    cancelAnimationFrame(jumpFrame);
    clearTimeout(highlightTimer);
    lane.setActive(false);
    transcript.setActive(false);
    // Unmounting can omit compositionend. A remounted native control starts a new composition.
    for (const controller of controllers.values())
    {
        controller.compose(false);
    }
});

function _displayKey(documentId: string): string
{
    return JSON.stringify([view.binding, documentId]);
}

function _scrollTranscript(): void
{
    if (!viewport || !$uiActivity.visible)
    {
        return;
    }
    const delta = viewport.scrollTop - previousScrollTop;
    previousScrollTop = viewport.scrollTop;
    const remaining = Math.max(0, viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop);
    hasLaterMessages = remaining > 2;
    // A clamped jump can leave the chosen question below the top reading edge.
    // Preserve that explicit selection until the viewport actually moves again.
    if (delta !== 0 || currentQuestion === null)
    {
        // Sweep the reading probe smoothly across the final visible reading area so
        // manual scrolling near the bottom steps through tail questions one by one.
        const visibleBottom = Math.max(32, viewport.clientHeight - Math.max(0, composerHeight - 24));
        const sweep = Math.max(0, visibleBottom - 32);
        const progress = sweep > 0 ? Math.max(0, Math.min(1, 1 - remaining / sweep)) : 1;
        const inset = 32 + progress * sweep;
        const edge = viewport.getBoundingClientRect().top + inset;
        const questions = Array.from(messagesElement?.querySelectorAll<HTMLElement>('article[data-role="user"]') ?? []);
        currentQuestion = virtualRows?.questionAt(inset) ?? questions.findLast(question =>
            question.getBoundingClientRect().top <= edge
        )?.dataset.messageId
            ?? questions[0]?.dataset.messageId
            ?? (!hasLaterMessages ? anchors.at(-1)?.id ?? null : null);
    }
    if (
        !hasLaterMessages
        && scrollMode.kind === "reading"
        && delta > 0
        && !viewport.closest(".scroll-area[data-dragging]")
    )
    {
        _setScrollMode({ kind: "following" });
    }
}

/** Change ownership atomically; old animation callbacks cannot apply a previous intent. */
function _setScrollMode(mode: ConversationScrollMode): number
{
    cancelAnimationFrame(jumpFrame);
    scrollMode = mode;
    return ++scrollIntent;
}

function _pauseFollowing(towardBottom = false): void
{
    // Consume any pending programmatic movement before handing ownership to user input.
    // Its delayed scroll event must not re-enable following after an upward wheel.
    _scrollTranscript();
    const atBottom = viewport && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 2;
    _setScrollMode({ kind: towardBottom && atBottom ? "following" : "reading" });
}

function _latest(): void
{
    if (
        disposed || !viewport || !$uiActivity.visible || scrollMode.kind === "latest"
        || followingLatest && !hasLaterMessages
    )
    {
        return;
    }
    const intent = _setScrollMode({ kind: "latest" });
    _scrollToLatest(intent);
}

function _scrollToLatest(intent: number): void
{
    if (disposed || !viewport)
    {
        _setScrollMode({ kind: "reading" });
        return;
    }
    const owner = viewport;
    const start = owner.scrollTop;
    const began = performance.now();
    // A bounded duration makes distant jumps faster without a long scroll animation.
    const milliseconds = duration(owner, "--motion-selection");
    const step = (now: number): void =>
    {
        if (disposed || intent !== scrollIntent || viewport !== owner || !$uiActivity.visible)
        {
            if (intent === scrollIntent)
            {
                _setScrollMode({ kind: "reading" });
            }
            return;
        }
        const destination = Math.max(0, owner.scrollHeight - owner.clientHeight);
        const progress = $motionAvailable ? Math.min(1, (now - began) / milliseconds) : 1;
        owner.scrollTop = start + (destination - start) * (1 - (1 - progress) ** 3);
        _scrollTranscript();
        if (progress < 1)
        {
            jumpFrame = requestAnimationFrame(step);
        }
        else
        {
            _setScrollMode({ kind: "following" });
            if (document.activeElement === root?.querySelector(".latest-message"))
            {
                owner.focus({ preventScroll: true });
            }
        }
    };
    jumpFrame = requestAnimationFrame(step);
}

function _jumpToQuestion(id: string): void
{
    const message = messages.find(candidate => candidate.id === id);
    const owner = viewport;
    if (!owner || !message || !virtualRows)
    {
        return;
    }
    const intent = _setScrollMode({ kind: "question", id });
    clearTimeout(highlightTimer);
    if (highlightedQuestion !== id)
    {
        highlightedQuestion = null;
    }
    const key = `message:${message.document.id}`;
    const start = owner.scrollTop;
    const began = performance.now();
    const milliseconds = duration(owner, "--motion-selection");
    const step = (now: number): void =>
    {
        if (intent !== scrollIntent || viewport !== owner || !$uiActivity.visible)
        {
            return;
        }
        const destination = virtualRows?.destination(key);
        if (destination === null || destination === undefined)
        {
            _setScrollMode({ kind: "reading" });
            return;
        }
        const progress = $motionAvailable && Math.abs(destination - start) > 1
            ? Math.min(1, (now - began) / milliseconds)
            : 1;
        owner.scrollTop = start + (destination - start) * (1 - (1 - progress) ** 3);
        if (progress < 1)
        {
            jumpFrame = requestAnimationFrame(step);
        }
        else
        {
            highlightedQuestion = id;
            highlightTimer = setTimeout(() =>
            {
                highlightedQuestion = null;
            }, 1200);
            _scrollTranscript();
            currentQuestion = id;
        }
    };
    jumpFrame = requestAnimationFrame(step);
}

async function _toggleRename(): Promise<void>
{
    renaming = !renaming;
    if (renaming)
    {
        if (view.rename)
        {
            const title = presentation.text(view.title, localization.locale);
            _controller(view.rename.id).edit(title);
            drafts = { ...drafts, [view.rename.id]: title };
        }
        await tick();
        const input = root?.querySelector<HTMLInputElement>(".rename-row input");
        input?.focus({ preventScroll: true });
        input?.select();
    }
    else
    {
        await tick();
        renameButton?.focus({ preventScroll: true });
    }
}

function _compositionHandler(owner: ConversationDraft): (active: boolean) => void
{
    return active => owner.compose(active);
}

function _insertFiles(
    owner: ConversationDraft
): (files: Array<Extract<ComposerPart, { kind: "file"; }>>, insert?: () => void) => void
{
    return (files, insert) => owner.insertFiles(files, insert);
}

function _attachmentError(owner: ConversationDraft): (error: string) => void
{
    return failure => owner.reportError(failure);
}

function _controller(id: string): ConversationDraft
{
    let controller = controllers.get(id);
    if (!controller)
    {
        controller = draftStore.controls(routeId, view).get(id);
        if (!controller)
        {
            throw new Error("Conversation control is not published.");
        }
        controllers.set(id, controller);
    }
    return controller;
}

function _authority(): ConversationInputSnapshot | undefined
{
    if (
        !authority || authority.routeId !== routeId || authority.binding !== view.binding
        || authority.nextSubmission === null
    )
    {
        return undefined;
    }
    const next = Math.max(authority.nextSubmission, consumed + 1);
    return { ...authority, nextSubmission: next <= 0xffffffff ? next : null };
}

function _recallInput(event: KeyboardEvent): void
{
    if (
        event.defaultPrevented || isCompositionKey(event) || event.altKey || event.ctrlKey || event.metaKey
        || event.shiftKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")
    )
    {
        return;
    }
    const input = composerInput;
    if (!input || input.parts.some(part => part.kind === "file"))
    {
        return;
    }
    if (input.selectionStart !== input.selectionEnd)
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
    const controller = _controller(view.composer.id);
    if (controller.canRecall(direction, messages))
    {
        event.preventDefault();
        void _recall(controller, direction, input);
    }
}

async function _recall(controller: ConversationDraft, direction: -1 | 1, input: ComposerEditor): Promise<void>
{
    historyError = null;
    const controlId = view.composer.id;
    try
    {
        if (await controller.recall(direction, messages, _readPrompt))
        {
            if (!input.element.isConnected || controllers.get(controlId) !== controller)
            {
                return;
            }
            drafts = { ...drafts, [controlId]: controller.text };
            composerParts = controller.parts;
            await tick();
            if (document.activeElement === input.element && input.value === controller.text)
            {
                input.selectEnd();
            }
        }
    }
    catch (failure)
    {
        if (input.element.isConnected && controllers.get(controlId) === controller)
        {
            historyError = operationErrorText(
                operationFailure(failure, "textReadFailed"),
                localization.locale,
                value => localization.text(value)
            );
        }
    }
}

async function _readPrompt(message: ConversationMessage): Promise<string>
{
    const document = message.document;
    const maxChars = view.composer.maxChars;
    if (document.utf16Length > maxChars * 2)
    {
        throw new Error("Historical input exceeds the composer limit.");
    }
    let text = "";
    for (let index = 0; index < document.totalChunks; index++)
    {
        const cached = index === 0
            ? content[JSON.stringify([message.id, document.id, document.revision])]
            : undefined;
        const chunk = cached && !(cached instanceof Error)
            ? cached
            : await transcript.text({ documentId: document.id, revision: document.revision, index });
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

async function _send(event: ConversationEvent): Promise<number | null>
{
    if ("submission_id" in event)
    {
        consumed = event.submission_id;
    }
    return await onEvent({ kind: "conversation", event });
}

async function _submit(id: string): Promise<void>
{
    const controller = _controller(id);
    const event = controller.submit(view, _authority());
    if (event?.kind !== "textSubmitted" && event?.kind !== "promptSubmitted")
    {
        return;
    }
    if (id === view.rename?.id)
    {
        pendingRename = event.submission_id;
    }
    if (await _send(event) === null)
    {
        if (disposed)
        {
            return;
        }
        controller.fail(event.submission_id);
    }
    else if (!disposed && id === view.composer.id)
    {
        // A newly accepted prompt owns its own turn even if a prior stop was still settling.
        stopping = false;
        pendingStop = null;
        _latest();
    }
}

async function _choose(controlId: string, value: string): Promise<void>
{
    const sequence = _authority()?.nextSubmission;
    if (!sequence)
    {
        return;
    }
    await _send({
        kind: "optionSelected",
        binding: view.binding,
        control_id: controlId,
        submission_id: sequence,
        value
    });
}

async function _action(action: Action): Promise<number | null>
{
    if (!action.enabled)
    {
        return null;
    }
    const admittedRevision = revision;
    const confirmed = action.confirmation_title
        ? await confirmAction({
            content: () => ({
                title: presentation.text(action.confirmation_title!, localization.locale),
                message: action.confirmation_description
                    ? presentation.text(action.confirmation_description, localization.locale)
                    : "",
                label: presentation.text(action.title, localization.locale)
            }),
            destructive: action.style === "destructive"
        })
        : false;
    if (disposed || (action.confirmation_title && (!confirmed || revision !== admittedRevision)))
    {
        return null;
    }
    const sequence = _authority()?.nextSubmission;
    if (!sequence || !view.actions.includes(action))
    {
        return null;
    }
    const receipt = await _send({
        kind: "actionInvoked",
        binding: view.binding,
        submission_id: sequence,
        action_id: action.id,
        invocation: confirmed ? "confirmed" : "explicit"
    });
    return receipt === null ? null : sequence;
}

async function _stop(): Promise<void>
{
    const action = stopAction;
    if (!action?.enabled || stopping)
    {
        return;
    }
    stopping = true;
    pendingStop = null;
    const submission = await _action(action);
    if (submission === null)
    {
        stopping = false;
        return;
    }
    if (stopAction?.enabled)
    {
        pendingStop = submission;
    }
    else
    {
        stopping = false;
    }
}

function _isInterrupted(message: ConversationMessage): boolean
{
    return typeof message.label === "object"
        && message.label !== null
        && "message" in message.label
        && message.label.message === "tool-interrupted";
}
</script>

{#snippet sessionSelect(select: ConversationView["selects"][number])}
    <Select
        alignLabel
        value={select.selectedValue}
        label={presentation.text(select.title, localization.locale)}
        options={select.options.map(option => ({
            value: option.value,
            label: presentation.text(option.title, localization.locale),
            group: option.group ? presentation.text(option.group, localization.locale) : undefined
        }))}
        disabled={!select.enabled}
        onChange={value => _choose(select.id, value)}
    />
{/snippet}

<svelte:document
    onselectionchange={() =>
    {
        const selection = document.getSelection();
        if (selection && !selection.isCollapsed && viewport?.contains(selection.anchorNode))
        {
            _pauseFollowing();
        }
    }}
/>
<svelte:window
    onkeydown={event =>
    {
        if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "a")
        {
            const selection = window.getSelection();
            const anchor = selection?.anchorNode?.parentElement?.closest(".message-body");
            if (
                selection && !selection.isCollapsed && anchor && root?.contains(anchor)
                && anchor.contains(selection.focusNode)
                && !selection.anchorNode?.parentElement?.closest("[contenteditable=true]")
            )
            {
                event.preventDefault();
                selection.selectAllChildren(anchor);
                return;
            }
        }
        if (event.key === "Escape" && !event.defaultPrevented && !isCompositionKey(event))
        {
            event.preventDefault();
            if (renaming)
            {
                void _toggleRename();
            }
            else
            {
                onBack();
            }
        }
    }}
/>
{#snippet emptyState()}
    <div class="conversation-empty" class:setup={!!view.setup}>
        <span class="empty-mark"><MessageCircleIcon size={30} strokeWidth={1.4} /></span>
        <h2>
            {#if view.setup}{presentation.text(view.setup.title, localization.locale)}
            {:else}{localization.text({ message: "conversation-empty-title" })}{/if}
        </h2>
        {#if view.setup && !view.loading}<p>
                {presentation.text(view.setup.description, localization.locale)}
            </p>{/if}
        {#if view.setup}
            {@const primary = view.actions.find(action => action.id === view.setup!.primaryActionId)}
            <div class="setup-paths">
                {#if primary}<Button
                        class="setup-start"
                        variant="primary"
                        size="action"
                        disabled={!primary.enabled}
                        onclick={() => _action(primary)}
                    >
                        <PlusIcon size={16} />
                        <span class="setup-action-label">{presentation.text(primary.title, localization.locale)}</span>
                        <ArrowRightIcon size={16} />
                    </Button>{/if}
                {#each view.setup.secondaryActionIds as id (id)}
                    {@const action = view.actions.find(candidate => candidate.id === id)!}
                    <Button
                        class="setup-history"
                        variant="outline"
                        disabled={!action.enabled}
                        onclick={() => _action(action)}
                    >
                        {#if action.icon}<ActionSymbol name={action.icon} plain />{/if}
                        <span class="setup-action-label">{presentation.text(action.title, localization.locale)}</span>
                        <ArrowRightIcon size={16} />
                    </Button>
                {/each}
            </div>
        {/if}
    </div>
{/snippet}

<section
    bind:this={root}
    style:--composer-clearance={`${composerHeight}px`}
    class="conversation"
    aria-label={presentation.text(view.title, localization.locale)}
>
    <header>
        <BackButton onclick={onBack} />
        <span class="conversation-mark" aria-hidden="true"><MessageCircleIcon size={18} strokeWidth={1.7} /></span>
        {#if renaming && view.rename}
            {@const control = view.rename}
            <form
                class="rename-row title-editor"
                onsubmit={event =>
                {
                    event.preventDefault();
                    if (drafts[control.id]?.trim())
                    {
                        void _submit(control.id);
                    }
                }}
            >
                <span class="title-mirror" aria-hidden="true">{drafts[control.id] || " "}</span>
                <input
                    aria-label={presentation.text(control.placeholder, localization.locale)}
                    value={drafts[control.id] ?? ""}
                    maxlength={control.maxChars}
                    oninput={event =>
                    {
                        _controller(control.id).edit(event.currentTarget.value);
                        drafts = { ...drafts, [control.id]: event.currentTarget.value };
                    }}
                    onkeydown={event =>
                    {
                        if (event.key === "Enter" && (isCompositionKey(event) || event.repeat))
                        {
                            event.preventDefault();
                        }
                    }}
                    oncompositionstart={() => _controller(control.id).compose(true)}
                    oncompositionend={() => _controller(control.id).compose(false)}
                />
            </form>
        {:else}
            <h1>{presentation.text(view.title, localization.locale)}</h1>
        {/if}
        {#if view.rename && !view.setup}
            <Button
                bind:ref={renameButton}
                class="icon-button rename-toggle"
                onclick={_toggleRename}
                aria-label={localization.text({ message: "conversation-edit-title" })}
                title={localization.text({ message: "conversation-edit-title" })}
                aria-expanded={renaming}
            >
                <PencilIcon size={15} />
            </Button>
        {/if}
        <div class="conversation-actions">
            {#each otherActions.filter(action =>
                action !== stopAction
                && !view.setup
            ) as action (action.id)}
                <Button
                    class="icon-button text-action"
                    disabled={!action.enabled}
                    onclick={() => _action(action)}
                    title={presentation.text(action.title, localization.locale)}
                    aria-label={presentation.text(action.title, localization.locale)}
                >
                    {#if action.icon}<ActionSymbol name={action.icon} plain />{/if}
                    {presentation.text(action.title, localization.locale)}
                </Button>
            {/each}
        </div>
        <ScanProgress label={view.loading ? presentation.text(view.loading, localization.locale) : null} />
    </header>
    {#if view.setup}
        <main class="conversation-onboarding">
            <ScrollArea class="conversation-onboarding-scroll">
                <div class="conversation-onboarding-body">{@render emptyState()}</div>
            </ScrollArea>
        </main>
    {:else}
        <div class="transcript">
            <ScrollArea
                bind:viewport
                class="conversation-scroll"
                onscroll={_scrollTranscript}
                ondragend={() => _pauseFollowing(true)}
                onpointerdown={event =>
                {
                    if (event.pointerType === "touch" || event.target instanceof Element && event.target.closest(".scroll-track"))
                    {
                        _pauseFollowing();
                    }
                }}
                onpointerup={event =>
                {
                    if (event.pointerType === "touch" || event.target instanceof Element && event.target.closest(".scroll-track"))
                    {
                        _pauseFollowing(true);
                    }
                }}
                onwheel={event =>
                {
                    if (event.deltaY !== 0)
                    {
                        _pauseFollowing(event.deltaY > 0);
                    }
                }}
                viewportProps={{
                    onkeydown: event =>
                    {
                        if (
                            !event.defaultPrevented && !isCompositionKey(event)
                            && (["ArrowUp", "PageUp", "Home"].includes(event.key)
                                || event.key === " " && event.shiftKey)
                        )
                        {
                            _pauseFollowing();
                        }
                        else if (
                            !event.defaultPrevented && !isCompositionKey(event)
                            && ["ArrowDown", "PageDown", "End", " "].includes(event.key)
                        )
                        {
                            _pauseFollowing(true);
                        }
                    }
                }}
            >
                <div
                    bind:this={messagesElement}
                    class="messages"
                    class:empty={view.transcript.count === 0 && !error && !historyError}
                >
                    {#if view.transcript.count === 0 && !error && !historyError && !view.loading}
                        {@render emptyState()}
                    {/if}
                    <div class="message-log">
                        {#snippet messageRow(message: ConversationMessage)}
                            {@const messagePresentation = presentation.extend([
                                ...(message.label ? [{ value: message.label, maximum: 256 }] : []),
                                ...(message.explanation ? [{ value: message.explanation, maximum: 2048 }] : []),
                                ...(message.details?.summary ? [{ value: message.details.summary, maximum: 1024 }] : [])
                            ])}
                            {@const result =
                            content[JSON.stringify([message.id, message.document.id, message.document.revision])]}
                            {@const snapshot = displayed[_displayKey(message.document.id)]}
                            {#if message.role !== "assistant" || message.document.utf16Length > 0 || (message.details?.attachments.length ?? 0) > 0
    || message.details?.summary || snapshot?.chunk.value || result instanceof Error}
                                <article
                                    class:question-highlight={highlightedQuestion === message.id}
                                    data-message-id={message.id}
                                    tabindex="-1"
                                    data-role={message.role}
                                    data-severity={message.severity}
                                    role={message.role === "system" ? "status" : undefined}
                                    aria-label={localization.text({ message: `conversation-role-${message.role}` })}
                                >
                                    {#if message.role === "system"}
                                        <div class="message-heading" aria-hidden="true">
                                            <InfoIcon size={14} strokeWidth={1.7} />
                                        </div>
                                    {/if}
                                    {#if message.label && (!isConversationActivity(message) || _isInterrupted(message))
    && messagePresentation.text(message.label, localization.locale)
        !== localization.text({ message: `conversation-role-${message.role}` })}<p class="message-label">
                                            {messagePresentation.text(message.label, localization.locale)}
                                        </p>{/if}
                                    {#snippet body()}
                                        {#if snapshot && message.role === "assistant"}
                                            <MarkdownBody
                                                document={snapshot.document}
                                                value={snapshot.chunk.value}
                                                streaming={view.working && message.id === timeline.lastAssistant}
                                                {scope}
                                                {viewport}
                                                {revision}
                                                onRead={request => lane.read(request)}
                                            />
                                        {:else if snapshot}
                                            <TextPreview
                                                eager
                                                content={{ kind: "text", value: snapshot.chunk.value, document: snapshot.document, syntax_highlighting: false }}
                                                {scope}
                                                {viewport}
                                                busy={busy || snapshot.document.revision !== message.document.revision}
                                                {revision}
                                                onRead={request => lane.read(request)}
                                            />
                                        {:else if result instanceof Error}
                                            <p role="alert">{result.message}</p>
                                            <Button variant="outline" onclick={() => lane.retry(message.id)}>{
                                                localization.text({ message: "action-retry" })
                                            }</Button>
                                        {:else}<p role="status" data-source-loading="true">
                                                {localization.text({ message: "view-loading-items" })}
                                            </p>{/if}
                                    {/snippet}
                                    {#if message.details?.summary && isConversationActivity(message)}
                                        <p
                                            class="activity-step"
                                            class:failed={message.severity === "error" || message.severity === "critical"}
                                        >
                                            {messagePresentation.text(message.details.summary, localization.locale)}
                                        </p>
                                    {:else if message.explanation}
                                        <p class="diagnostic-explanation">
                                            {messagePresentation.text(message.explanation, localization.locale)}
                                        </p>
                                        <div class="diagnostic-body">{@render body()}</div>
                                    {:else}
                                        <div class="message-body">{@render body()}</div>
                                    {/if}
                                    {#each message.details?.attachments ?? [] as attachment (attachment.source.id)}
                                        <ConversationAttachment {attachment} onRead={request => lane.read(request)} />
                                    {/each}
                                    {#if message.role === "user" || message.role === "system"
    || message.role === "assistant" && !isConversationActivity(message)}
                                        <ConversationMessageActions
                                            {message}
                                            copyPrefix={[
                                                message.role === "system" && message.label ? messagePresentation.text(message.label, localization.locale) : "",
                                                message.explanation ? messagePresentation.text(message.explanation, localization.locale) : ""
                                            ].filter(Boolean).join("\n\n")}
                                            onRead={request => lane.read(request)}
                                        />
                                    {/if}
                                </article>
                            {/if}
                        {/snippet}
                        {#snippet activityRecord(turn: ConversationTurn)}
                            {@const active = working && turn.id === timeline.latest?.id}
                            {@const attention = turn.activity.some(_isInterrupted)}
                            <!-- Empty records remain mounted only for the working row's exit transition. -->
                            <ConversationActivity
                                durationMs={turn.durationMs}
                                working={active || turn.activity.length === 0}
                                {attention}
                                expanded={disclosures.get(turn.id)?.working === active && disclosures.get(turn.id)?.attention === attention
                                ? disclosures.get(turn.id)?.open
                                : undefined}
                                onToggle={open => disclosures.set(turn.id, { working: active, attention, open })}
                                hasDetails={turn.activity.length > 0}
                            >
                                <ConversationRows
                                    compact
                                    rows={turn.activity.map(message => ({
                                        key: `detail:${message.document.id}`,
                                        kind: "message" as const,
                                        turnId: turn.id,
                                        message
                                    }))}
                                    {viewport}
                                    following={followingLatest}
                                    onRange={rows => _visibleRange(turn.id, rows)}
                                >
                                    {#snippet children(row: ConversationRow)}
                                        {#if row.kind === "message"}{@render messageRow(row.message)}{/if}
                                    {/snippet}
                                </ConversationRows>
                            </ConversationActivity>
                        {/snippet}
                        <!-- Native message order is authoritative. Records are renderer-only disclosure anchors. -->
                        <ConversationRows
                            bind:this={virtualRows}
                            collection={timeline.rows}
                            motionTurn={timeline.latest?.id}
                            smoothFollow={working}
                            {viewport}
                            following={followingLatest}
                            onRange={rows => _visibleRange("transcript", rows)}
                        >
                            {#snippet children(row: ConversationRow)}
                                {#if row.kind === "activity"}{@render activityRecord(row.turn)}
                                {:else}{@render messageRow(row.message)}{/if}
                            {/snippet}
                        </ConversationRows>
                        {#if working && !timeline.latest}
                            <ConversationActivity durationMs={null} working hasDetails={false} />
                        {/if}
                        {#if error}
                            <article data-role="system" data-severity="error" role="alert">
                                <div class="message-heading" aria-hidden="true">
                                    <InfoIcon size={14} strokeWidth={1.7} />
                                </div>
                                <p>{error}</p>
                            </article>
                        {/if}
                        {#if historyError}<article data-role="system" data-severity="error" role="alert">
                                <div class="message-heading" aria-hidden="true">
                                    <InfoIcon size={14} strokeWidth={1.7} />
                                </div>
                                <p>{historyError}</p>
                            </article>{/if}
                    </div>
                </div>
            </ScrollArea>
            <ConversationNavigation
                {anchors}
                current={scrollMode.kind === "question" ? scrollMode.id : currentQuestion}
                onJump={_jumpToQuestion}
            />
            <div class="latest-position">
                {#if hasLaterMessages}
                    <span
                        class="latest-surface"
                        transition:_latestTransition
                    >
                        <Button
                            class="latest-message"
                            onclick={_latest}
                            aria-label={localization.text({ message: "conversation-latest" })}
                            title={localization.text({ message: "conversation-latest" })}
                        ><ArrowDownIcon size={19} strokeWidth={1.7} /></Button>
                    </span>
                {/if}
            </div>
        </div>
        <footer bind:clientHeight={composerHeight}>
            {#if view.permissions.length > 0}<div
                    class="permission-presence"
                    transition:slide={{ duration: root && $motionAvailable ? duration(root, "--motion-selection") : 0 }}
                >
                    <ScrollArea class="permission-scroll"><div class="permissions">
                            {#each view.permissions as permission, index (permission.id)}
                                {@const title = presentation.text(permission.description, localization.locale)}
                                {@const detail = permission.details}
                                <fieldset
                                    aria-labelledby={`${permissionId}-${index}-title`}
                                    aria-describedby={detail ? `${permissionId}-${index}-detail` : undefined}
                                    disabled={!authority || authority.consumedPermissions.includes(permission.id)}
                                >
                                    <div class="permission-heading" id={`${permissionId}-${index}-title`}>
                                        <LockKeyholeIcon size={15} /><span>{title}</span>
                                    </div>
                                    {#if detail}<p
                                            class="permission-description"
                                            id={`${permissionId}-${index}-detail`}
                                        >
                                            {detail}
                                        </p>{/if}
                                    <div class="permission-options">
                                        {#each permission.options as option (option.id)}
                                            <Button
                                                variant="outline"
                                                class="permission-option"
                                                onclick={() => _send({ kind: "permissionSelected", binding: view.binding, request_id: permission.id, option_id: option.id })}
                                            >
                                                {presentation.text(option.title, localization.locale)}
                                            </Button>
                                        {/each}
                                    </div>
                                </fieldset>
                            {/each}
                        </div></ScrollArea>
                </div>{/if}
            {#if commandCompletions.length}
                <div
                    class="command-completions"
                    role="listbox"
                    aria-label="Commands"
                    transition:slide={{ duration: root && $motionAvailable ? duration(root, "--motion-enter") : 0 }}
                >
                    <ScrollArea class="command-completions-scroll">
                        <div class="command-completions-list">
                            {#each commandCompletions as value, index (value)}
                                <button
                                    type="button"
                                    role="option"
                                    aria-selected={index === completionIndex}
                                    onmousedown={event => event.preventDefault()}
                                    onclick={() => _completeCommand(value)}
                                >
                                    {value}
                                </button>
                            {/each}
                        </div>
                    </ScrollArea>
                </div>
            {/if}
            {#key `${routeId}:${view.binding}:${view.composer.id}`}
                {@const owner = controllers.get(view.composer.id)}
                {#if owner}
                    <Composer
                        parts={composerParts}
                        maxChars={view.composer.maxChars}
                        bind:editor={composerInput}
                        placeholder={presentation.text(view.composer.placeholder, localization.locale)}
                        sendLabel={presentation.text(view.actions.find(action => action.id === view.composer.actionId)!.title, localization.locale)}
                        stopLabel={stopAction ? presentation.text(stopAction.title, localization.locale) : ""}
                        canStop={canStop}
                        onChange={parts =>
                        {
                            historyError = null;
                            _controller(view.composer.id).editParts(parts);
                        }}
                        onSubmit={() =>
                        {
                            void _submit(view.composer.id);
                        }}
                        onStop={stopAction
                        ? () =>
                        {
                            void _stop();
                        }
                        : undefined}
                        onCompose={_compositionHandler(owner)}
                        onInsertFiles={_insertFiles(owner)}
                        attachmentError={composerError}
                        onAttachmentError={_attachmentError(owner)}
                        onPickFiles={onPickFiles}
                        onListenDrop={receive =>
                        onListenDrop(event =>
                        {
                            if ($uiActivity.visible && event.routeId === routeId && event.binding === view.binding)
                            {
                                receive(
                                    event.kind === "files"
                                        ? {
                                            files: event.files.filter(
                                                (part): part is Extract<ComposerPart, { kind: "file"; }> => part.kind === "file"
                                            ),
                                            x: event.x,
                                            y: event.y
                                        }
                                        : { error: event.message, x: event.x, y: event.y }
                                );
                            }
                        })}
                        onKeyDown={event =>
                        {
                            if (commandCompletions.length && !isCompositionKey(event))
                            {
                                if (event.key === "ArrowUp" || event.key === "ArrowDown")
                                {
                                    event.preventDefault();
                                    completionIndex = (completionIndex + (event.key === "ArrowDown" ? 1 : -1) + commandCompletions.length)
                                        % commandCompletions.length;
                                    return;
                                }
                                if (event.key === "Tab")
                                {
                                    event.preventDefault();
                                    const completion = commandCompletions[completionIndex] ?? commandCompletions[0];
                                    if (completion)
                                    {
                                        _completeCommand(completion);
                                    }
                                    return;
                                }
                            }
                            _recallInput(event);
                        }}
                    >
                        {#snippet context()}
                            <div class="conversation-status-bar">
                                <dl class="conversation-summary">
                                    {#each view.selects as select (select.id)}
                                        <div>
                                            <dt>{presentation.text(select.title, localization.locale)}</dt>
                                            <dd>{@render sessionSelect(select)}</dd>
                                        </div>
                                    {/each}
                                </dl>
                                {#if view.metadata.length}
                                    <span
                                        class="context-presence"
                                        transition:fade={{ duration: root && $motionAvailable ? duration(root, "--motion-enter") : 0 }}
                                    ><LinkPreview.Root
                                            bind:open={contextOpen}
                                            openDelay={350}
                                            closeDelay={150}
                                            ignoreNonKeyboardFocus
                                        >
                                            <LinkPreview.Trigger
                                                aria-label={localization.text({ message: "view-details" })}
                                            >
                                                {#snippet child({ props })}
                                                    <Button
                                                        {...props}
                                                        class="context-details-trigger"
                                                        onclick={() =>
                                                        {
                                                            contextOpen = !contextOpen;
                                                        }}
                                                    >
                                                        <InfoIcon size={16} />
                                                    </Button>
                                                {/snippet}
                                            </LinkPreview.Trigger>
                                            {#if $uiActivity.visible && $uiActivity.focused}
                                                <LinkPreview.Portal>
                                                    <LinkPreview.Content
                                                        {...{ [popupKey]: popupMotion }}
                                                        class="popup-surface conversation-details"
                                                        aria-label={localization.text({ message: "view-details" })}
                                                        align="end"
                                                        sideOffset={6}
                                                        collisionPadding={12}
                                                        onEscapeKeydown={event => event.stopPropagation()}
                                                    >
                                                        <ScrollArea class="conversation-details-scroll">
                                                            <h2>{localization.text({ message: "view-details" })}</h2>
                                                            <dl class="conversation-context">
                                                                {#each view.metadata as entry, index (index)}
                                                                    {@const value = presentation.text(
                                                                        entry.value,
                                                                        localization.locale
                                                                    )}
                                                                    {@const lines = value.split("\n").filter(line =>
                                                                        line.trim()
                                                                    )}
                                                                    <div>
                                                                        <dt>
                                                                            {
                                                                                presentation.text(entry.title, localization.locale)
                                                                            }
                                                                        </dt>
                                                                        <dd>
                                                                            {#if lines.length > 1}
                                                                                <ul class="metadata-values">
                                                                                    {#each lines as line, lineIndex (lineIndex)}
                                                                                        <li>{line}</li>
                                                                                    {/each}
                                                                                </ul>
                                                                            {:else}
                                                                                {lines[0] ?? ""}
                                                                            {/if}
                                                                            {#if entry.copyable}
                                                                                <CopyButton
                                                                                    read={() => Promise.resolve(value)}
                                                                                    revision={value}
                                                                                />
                                                                            {/if}
                                                                        </dd>
                                                                    </div>
                                                                {/each}
                                                            </dl>
                                                        </ScrollArea>
                                                    </LinkPreview.Content>
                                                </LinkPreview.Portal>
                                            {/if}
                                        </LinkPreview.Root></span>
                                {/if}
                            </div>
                        {/snippet}
                    </Composer>
                {/if}
            {/key}
        </footer>
    {/if}
</section>

<style>
.command-completions { position: absolute; inset-inline: 0; bottom: calc(100% + var(--space-2)); z-index: 10; display: flex; flex-direction: column; min-height: 0; padding: .25rem; background: var(--surface-popup); border: 1px solid var(--border-subtle); border-radius: var(--control-radius); box-shadow: var(--shadow-popup); }
:global(.command-completions-scroll) { flex: 0 1 auto; max-height: 10rem; }
.command-completions-list { display: flex; flex-direction: column; }
.command-completions button { width: 100%; text-align: start; padding: .4rem .6rem; background: transparent; border: 0; color: var(--text-primary); font: inherit; border-radius: var(--control-radius); }
@media (hover: hover) and (pointer: fine) {
  .command-completions button:hover { background: var(--surface-hovered); }
}
.command-completions button[aria-selected="true"] { background: var(--surface-selected); }

.transcript { grid-column: 1; grid-row: 2 / 4; margin-bottom: .5rem; position: relative; display: flex; min-width: 0; min-height: 0; background: var(--surface-window); padding-inline: 0; }
.latest-position { position: absolute; inset-inline: 0; bottom: calc(var(--composer-clearance) + .625rem); height: 2rem; display: flex; align-items: center; justify-content: center; pointer-events: none; }
.latest-surface { display: inline-flex; border: 1px solid var(--border-subtle); border-radius: 50%; background: var(--surface-popup); box-shadow: var(--shadow-popup); }
.latest-position :global(button) { pointer-events: auto; width: 2rem; height: 2rem; min-height: 0; padding: 0; border: 0; border-radius: 50%; color: var(--text-secondary); }
.conversation { --composer-radius: 18px; --conversation-inset: max(4.75rem, calc((100% - 44rem) / 2)); display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; width: 100%; height: 100%; min-height: 0; overflow: hidden; border-radius: var(--radius-window); background: var(--surface-window); color: var(--text-primary); }
header { position: relative; flex-shrink: 0; display: flex; align-items: center; gap: var(--space-2); box-sizing: border-box; height: var(--search-height); padding: 0 var(--space-5) 0 var(--collection-icon-inset); border-bottom: 1px solid var(--border-subtle); }
.conversation :global(.icon-button) { display: inline-flex; align-items: center; justify-content: center; width: 1.875rem; height: 1.875rem; min-height: 0; line-height: 1; padding: 0; flex-shrink: 0; border-radius: var(--control-radius); color: var(--text-secondary); }
@media (min-width: 760px) { header { padding-inline-end: var(--conversation-inset); } .conversation-actions :global(button:last-child) { padding-inline-end: 0; } }
header :global(svg) { display: block; }
.conversation :global(.text-action) { width: auto; padding-inline: .5rem; gap: var(--space-2); font-size: var(--font-meta); line-height: 1; }
.conversation-mark { display: grid; place-items: center; width: 1.875rem; height: 1.875rem; border-radius: 8px; color: var(--accent); background: var(--control-surface); flex-shrink: 0; }
h1 { min-width: 0; max-width: min(28rem, 40vw); margin: 0; font-size: var(--font-row); line-height: 2rem; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-actions { display: flex; align-items: center; gap: var(--space-1); margin-inline-start: auto; padding-inline-start: var(--space-2); }
.conversation :global(.conversation-scroll) { flex: 1; min-height: 0; padding-inline: 0; margin-bottom: var(--composer-radius); }
.conversation :global(.conversation-scroll > .scroll-viewport) { scroll-padding-bottom: calc(var(--composer-clearance) + 1rem - var(--composer-radius)); }
.conversation :global(.conversation-scroll > .scroll-track) { inset-inline-end: 2.75rem; }
/* Rounded composer edges extend slightly beyond the reading column for optical alignment. */
.messages, footer { box-sizing: border-box; width: calc(100% - 2 * var(--conversation-inset)); margin-inline: auto; }
footer { width: calc(100% - 2 * var(--conversation-inset) + 12px); }
.messages { box-sizing: border-box; display: flex; flex-direction: column; gap: 1rem; padding: 1.25rem 0 calc(var(--composer-clearance) + 1rem - var(--composer-radius)); }
.message-log { display: flex; flex-direction: column; gap: 1rem; opacity: 1; }
.messages.empty { min-height: 14rem; justify-content: center; }
.conversation-onboarding { grid-row: 2 / 4; min-height: 0; display: flex; flex-direction: column; }
:global(.conversation-onboarding-scroll) { flex: 1; min-height: 0; }
.conversation-onboarding-body { box-sizing: border-box; flex: 1 0 auto; display: flex; flex-direction: column; padding: 2rem 1.25rem 5rem; }
.conversation-onboarding .conversation-empty { flex-shrink: 0; width: min(100%, 22rem); margin: auto; }
.conversation-empty { display: flex; flex-direction: column; align-items: center; text-align: center; max-width: 22rem; margin: 1.5rem auto; }
.empty-mark { display: grid; place-items: center; width: 3.5rem; height: 3.5rem; border: 1px solid var(--border-subtle); border-radius: 16px; color: var(--text-secondary); background: var(--control-surface); margin-bottom: 1rem; }
.conversation-empty h2 { margin: 0; font-size: 1rem; font-weight: 600; }
.conversation-empty p { margin: .5rem 0 0; font-size: var(--font-meta); line-height: 1.6; color: var(--text-secondary); }
.setup-paths { display: flex; flex-direction: column; gap: .75rem; width: 100%; margin-top: 1.25rem; }
:global(button.setup-history) { display: flex; width: 100%; min-height: 3.25rem; gap: .75rem; padding: .875rem 1rem; border-radius: 12px; text-align: start; --control-surface: var(--surface-accent); --control-surface-hover: color-mix(in srgb, var(--surface-accent), var(--accent) 7%); --control-surface-pressed: color-mix(in srgb, var(--surface-accent), var(--accent) 13%); --control-foreground: var(--accent); --control-border: transparent; --control-border-hover: transparent; }
.setup-action-label { flex: 1; }
:global(button.setup-start) { display: flex; width: 100%; min-height: 3.25rem; gap: .75rem; padding: .875rem 1rem; border-radius: 12px; text-align: start; }
article:focus { outline: none; }
.activity-step { margin: 0; color: var(--text-secondary); font-size: var(--font-meta); line-height: 1.5; overflow-wrap: anywhere; }
.activity-step.failed { color: var(--text-danger); }
/* Keep the highlight above the bubble fill and below all selectable content. */
article[data-role="user"] > .message-body::after { content: ""; position: absolute; z-index: -1; inset: 0; border-radius: inherit; background: var(--surface-accent); pointer-events: none; opacity: 0; transition: opacity var(--motion-highlight-fade) var(--motion-menu-settle-ease); }
article[data-role="user"].question-highlight > .message-body::after { opacity: 1; transition-duration: var(--motion-enter); transition-timing-function: var(--motion-ease); }
:global(:root[data-ui-active="false"]) article[data-role="user"] > .message-body::after { transition: none; }
@media (prefers-reduced-motion: reduce) { article[data-role="user"] > .message-body::after { transition: none; } }
article { position: relative; min-width: 0; padding: .25rem 0; }
article[data-role="user"] { align-self: flex-end; box-sizing: border-box; width: fit-content; max-width: 85%; padding: 0; }
article[data-role="user"] > .message-body { position: relative; isolation: isolate; padding: .5rem .875rem; border-radius: 14px; background: var(--surface-hovered); }
article[data-role="assistant"] + article[data-role="user"] { margin-top: .75rem; }
article[data-role="system"] { padding-inline-start: 1.75rem; }
article[data-role="system"] { border-inline-start: 2px solid var(--border-subtle); color: var(--text-secondary); }
article[data-role="tool"] { color: var(--text-secondary); }
.message-heading { position: absolute; inset-inline-start: .25rem; top: .25rem; display: grid; place-items: center; width: 1.125rem; height: 1.125rem; color: var(--text-secondary); }
article[data-severity="error"], article[data-severity="critical"] { color: var(--text-danger); border-inline-start: 2px solid currentColor; }
article[data-severity="error"] .message-label, article[data-severity="critical"] .message-label,
article[data-severity="error"] .message-heading, article[data-severity="critical"] .message-heading,
article[data-severity="error"] :global(.text-document), article[data-severity="critical"] :global(.text-document) { color: var(--text-danger); }
.message-label { margin: 0 0 .35rem; color: var(--text-secondary); font-size: .75rem; line-height: 1.125rem; }
.messages :global(.text-document) { font-family: inherit; font-size: var(--font-row); line-height: 1.65; }
article[data-role="tool"] :global(.text-document) { font-family: ui-monospace, "SFMono-Regular", Consolas, monospace; font-size: var(--font-meta); }

footer { position: relative; grid-column: 1; grid-row: 3; z-index: 1; box-sizing: border-box; flex-shrink: 1; min-height: 0; padding: .75rem 0 0; margin-bottom: .5rem; display: flex; flex-direction: column; gap: .6rem; }
.title-editor { position: relative; min-width: 0; flex: 0 1 auto; width: max-content; max-width: min(28rem, 40vw); height: 2rem; margin: 0; }
.title-mirror { display: block; min-width: 2ch; overflow: hidden; visibility: hidden; white-space: pre; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
.title-editor input { position: absolute; inset: 0; min-width: 0; width: 100%; box-sizing: border-box; height: 2rem; padding: 0; color: var(--text-primary); background: transparent; border: 0; box-shadow: inset 0 -1px var(--accent); border-radius: 0; outline: none; font: inherit; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
.context-presence { display: inline-flex; flex-shrink: 0; }
.conversation-status-bar { display: flex; align-items: center; gap: .5rem; min-width: 0; width: 100%; min-height: 1.75rem; }
.conversation-summary { min-width: 0; flex: 1; display: flex; align-items: center; gap: .5rem; margin: 0; color: var(--text-secondary); font-size: .75rem; }
.conversation-summary > div { display: flex; align-items: center; min-width: 0; max-width: 44ch; }
.conversation-summary > div:has(:global(.select-trigger)) { flex: 0 1 7.5rem; min-width: 4.5rem; max-width: 45%; }
.conversation-summary > div:has(:global(.select-trigger)) dd { width: 100%; }
.conversation-summary :global(.select-trigger) { width: 100%; height: 1.75rem; min-height: 1.75rem; padding: .15rem .4rem .15rem 0; gap: .4rem; border-color: transparent; --control-surface: transparent; --control-surface-hover: var(--surface-hovered); --control-surface-pressed: var(--surface-hovered); font-size: inherit; color: var(--text-primary); }
.conversation-summary :global(.select-trigger[aria-expanded="true"]) { background: var(--surface-hovered); }
.conversation-summary dd { min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-summary dt { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; border: 0; }
.conversation-status-bar :global(.context-details-trigger) { display: grid; place-items: center; cursor: pointer; width: 1.75rem; height: 1.75rem; min-height: 1.75rem; padding: 0; flex-shrink: 0; border-radius: 50%; color: var(--text-secondary); }
:global(.conversation-details) { z-index: 20; width: min(28rem, calc(100vw - 24px)); display: flex; flex-direction: column; max-height: min(32rem, var(--bits-link-preview-content-available-height)); overflow: hidden; padding: 1rem; font-size: var(--font-meta); transform: translateY(0); transform-origin: var(--bits-link-preview-content-transform-origin); }
:global(.conversation-details[data-state="closed"]) { opacity: 0; transform: translateY(4px); }
:global(.conversation-details h2) { margin: 0 0 .85rem; color: var(--text-primary); font-size: var(--font-control); font-weight: 600; }
.conversation-context { display: flex; flex-direction: column; gap: .85rem; margin: 0; color: var(--text-secondary); }
.conversation-context > div { display: flex; flex-direction: column; gap: .25rem; min-width: 0; }
.conversation-context dd :global(.copy-button) { display: inline-flex; vertical-align: middle; margin-inline-start: .375rem; }
.metadata-values { display: flex; flex-direction: column; gap: .5rem; margin: 0; padding-inline-start: 1rem; list-style-type: disc; white-space: normal; }
.metadata-values li { padding-inline-start: .15rem; }
.metadata-values li::marker { color: var(--text-tertiary); font-size: .75em; }
.conversation-context dt { color: var(--text-tertiary); font-size: .7rem; }
.conversation-context dd { min-width: 0; margin: 0; color: var(--text-primary); line-height: 1.45; overflow-wrap: anywhere; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
.permission-presence { min-height: 0; flex: 0 1 auto; }
:global(.permission-scroll) { flex: 0 1 auto; max-height: min(24rem, 48vh); }
.permissions { display: flex; flex-direction: column; min-height: 0; gap: .5rem; }
fieldset { flex-shrink: 0; min-width: 0; margin: 0; padding: .85rem; border: 1px solid var(--control-border); border-radius: 12px; background: var(--control-surface); }
.permission-heading { display: flex; align-items: flex-start; gap: .5rem; color: var(--text-primary); font-size: var(--font-meta); font-weight: 600; line-height: 1.5; overflow-wrap: anywhere; }
.permission-heading :global(svg) { flex-shrink: 0; margin-top: .15rem; color: var(--text-secondary); }
.permission-description { margin: .65rem 0 0; padding: .65rem .75rem; border: 1px solid var(--control-border); border-radius: 8px; color: var(--text-secondary); font-family: ui-monospace, "SFMono-Regular", Consolas, monospace; font-size: .75rem; line-height: 1.5; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
.permission-options { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); gap: .4rem; margin-top: .75rem; }
.permission-options :global(button.permission-option) { display: block; width: 100%; min-width: 0; min-height: 2.125rem; padding: .45rem .65rem; text-align: start; font-size: var(--font-meta); line-height: 1.4; white-space: normal; overflow-wrap: anywhere; }

p { overflow-wrap: anywhere; }
p[role="alert"] { margin: .5rem 1rem; font-size: var(--font-meta); color: var(--text-danger); }
@media (max-width: 480px) { .messages { padding-top: 1rem; } .conversation-mark { display: none; } }
.diagnostic-explanation { margin: 0; line-height: 1.6; }
.diagnostic-body { margin-block-start: var(--space-3); overflow-wrap: anywhere; }
</style>
