<script lang="ts">
import { onDestroy, untrack } from "svelte";
import { cubicOut } from "svelte/easing";

import { localization } from "../../localization/state.svelte";
import { uiActivity } from "../../ui/activity";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import { isCompositionKey } from "../../ui/keyboard";
import Composer from "../composer/Composer.svelte";
import ArrowDownIcon from "../icons/ArrowDownIcon.svelte";
import InfoIcon from "../icons/InfoIcon.svelte";
import { motionAvailability } from "../motion/policy";
import { duration } from "../motion/tokens";
import Button from "../ui/Button.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import ConversationActivity from "./ConversationActivity.svelte";
import ConversationContextBar from "./ConversationContextBar.svelte";
import { ConversationController } from "./ConversationController.svelte";
import ConversationEmpty from "./ConversationEmpty.svelte";
import ConversationHeader from "./ConversationHeader.svelte";
import ConversationMessageRow from "./ConversationMessageRow.svelte";
import ConversationNavigation from "./ConversationNavigation.svelte";
import ConversationPermissions from "./ConversationPermissions.svelte";
import ConversationRows from "./ConversationRows.svelte";
import { ConversationScroller } from "./ConversationScroller.svelte";

import type { ConversationRow } from "./ConversationRow";
import type { ConversationTurn } from "./ConversationTurn";
import type { ConversationDraftStore } from "../../bridge/ConversationDraftStore";
import type { ComposerEditor } from "../composer/ComposerEditor";
import type { ComposerPart } from "../composer/ComposerPart";
import type { ComposerDropEvent } from "../../generated/ComposerDropEvent";
import type { ConversationInputSnapshot } from "../../generated/ConversationInputSnapshot";
import type { ConversationView } from "../../generated/ConversationView";
import type { SourceChunk } from "../../generated/SourceChunk";
import type { SourceRead } from "../../generated/SourceRead";
import type { TextPresentation } from "../../localization/TextPresentation";
import type { ViewInteraction } from "../../types/ViewInteraction";

const {
    view,
    routeId,
    revision,
    extensionId = "",
    resourceOrigin = "",
    authority,
    draftStore,
    presentation,
    scope,
    busy,
    error,
    onEvent,
    onSourceRead,
    onPickFiles,
    onOpenLocalFile,
    onListenDrop,
    onBack
}: {
    view: ConversationView;
    routeId: number;
    revision: number;
    extensionId?: string;
    resourceOrigin?: string;
    authority: ConversationInputSnapshot | undefined;
    draftStore: ConversationDraftStore;
    presentation: TextPresentation;
    scope: string;
    busy: boolean;
    error: string | null;
    onEvent: (event: ViewInteraction, options?: { priority?: boolean; }) => Promise<number | null>;
    onSourceRead: (read: SourceRead) => Promise<SourceChunk>;
    onPickFiles: () => Promise<Array<Extract<ComposerPart, { kind: "file"; }>>>;
    onOpenLocalFile: (target: string) => Promise<void>;
    onListenDrop: (listener: (event: ComposerDropEvent) => void) => () => void;
    onBack: () => void;
} = $props();

const motionAvailable = motionAvailability();
let root = $state<HTMLElement>();
let focusPending = true;
let focusedComposer: ComposerEditor | undefined;
let wasLoading = false;
let composerInput = $state<ComposerEditor>();
let renameButton = $state<HTMLButtonElement>();
let viewport = $state<HTMLDivElement | null>(null);
let messagesElement = $state<HTMLDivElement>();
let virtualRows = $state<ConversationRows>();
let conversationHeight = $state(0);
let headerHeight = $state(0);
let permissionHeight = $state(0);

const scrollerHost: { current?: ConversationScroller; } = {};

const controller: ConversationController = new ConversationController({
    view: () => view,
    routeId: () => routeId,
    revision: () => revision,
    authority: () => authority,
    draftStore: () => draftStore,
    presentation: () => presentation,
    visible: () => $uiActivity.visible,
    root: () => root,
    renameButton: () => renameButton,
    composerInput: () => composerInput,
    jumpToLatest: () => scrollerHost.current?.jumpToLatest(),
    onEvent: async (event, options) => onEvent(event, options),
    onSourceRead: async read => onSourceRead(read),
    onTranscriptHydrated: (bindingKey, count) =>
    {
        void scrollerHost.current?.applyPendingRestore(bindingKey, count);
    }
});

const scroller: ConversationScroller = new ConversationScroller({
    anchors: () => controller.timeline.anchors,
    messageById: id => controller.messagesById.get(id),
    messagesElement: () => messagesElement,
    motionAvailable: () => $motionAvailable,
    root: () => root,
    viewport: () => viewport,
    virtualRows: () => virtualRows,
    visible: () => $uiActivity.visible
});
scrollerHost.current = scroller;

const timeline = controller.timeline;
const permissionMaxHeight = $derived(
    conversationHeight > 0
        ? Math.max(0, conversationHeight - headerHeight - scroller.composerHeight - 24)
        : 0
);

$effect.pre(() =>
{
    void view;
    void routeId;
    untrack(() =>
    {
        if (controller.syncBinding())
        {
            focusPending = true;
        }
        else
        {
            controller.syncDraftControls();
        }
    });
});
$effect(() =>
{
    const bindingKey = `${routeId}:${view.binding}`;
    untrack(() =>
    {
        scroller.switchBinding(bindingKey);
    });
});
$effect(() =>
{
    const source = view.transcript;
    untrack(() => controller.transcript.replace(source));
});
$effect(() =>
{
    const active = $uiActivity.visible;
    untrack(() =>
    {
        controller.transcript.setActive(active);
        controller.lane.setActive(active);
    });
});
$effect(() =>
{
    const active = view.working;
    untrack(() => controller.timeline.setWorking(active));
});
$effect(() =>
{
    if (controller.completionIndex >= controller.commandCompletions.length)
    {
        controller.completionIndex = 0;
    }
});
$effect(() =>
{
    controller.syncStopState();
});
$effect(() =>
{
    if (!$uiActivity.visible || !$uiActivity.focused)
    {
        controller.contextOpen = false;
    }
});
$effect(() =>
{
    const active = $uiActivity.visible && $uiActivity.focused;
    const composer = composerInput;
    const loading = Boolean(view.loading);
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
            if (focusPending || composer !== focusedComposer || (finishedLoading && focusVacant))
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
        frame = requestAnimationFrame(() => scroller.handleScroll());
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
    const visible = controller.visibleMessages;
    untrack(() => controller.syncVisibleMessages(visible, scroller.followingLatest));
});
$effect(() =>
{
    const id = view.composer.id;
    const owner = controller.controllers.get(id);
    return untrack(() =>
        owner?.subscribe(() =>
        {
            controller.composerParts = owner.parts;
            controller.composerError = owner.error;
            controller.drafts.set(id, owner.text);
        })
    );
});
$effect(() =>
{
    controller.syncPendingRename();
});

onDestroy(() =>
{
    scroller.dispose();
    controller.dispose();
});

function _latestTransition(
    element: Element
): { css: (t: number) => string; duration: number; easing: (t: number) => number; }
{
    return {
        duration: $motionAvailable ? duration(element, "--motion-enter") : 0,
        easing: cubicOut,
        css: t => `opacity: ${t}; transform: translateY(${(1 - t) * 6}px) scale(${0.92 + 0.08 * t});`
    };
}
</script>

<svelte:document
    onselectionchange={() =>
    {
        const selection = document.getSelection();
        if (selection && !selection.isCollapsed && viewport?.contains(selection.anchorNode))
        {
            scroller.pauseFollowing();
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
            if (controller.renaming)
            {
                void controller.toggleRename();
            }
            else
            {
                onBack();
            }
        }
    }}
/>

<section
    bind:this={root}
    bind:clientHeight={conversationHeight}
    style:--permission-max-height={permissionMaxHeight > 0 ? `${permissionMaxHeight}px` : undefined}
    style:--composer-clearance={`${scroller.composerHeight}px`}
    style:--permission-clearance={`${view.permissions.length > 0 && permissionHeight > 0 ? permissionHeight + 8 : 0}px`}
    class="conversation"
    aria-label={presentation.text(view.title, localization.locale)}
>
    <ConversationHeader
        {view}
        {presentation}
        {extensionId}
        {resourceOrigin}
        actions={controller.otherActions.filter(action => action !== controller.stopAction)}
        renaming={controller.renaming}
        renameDraft={view.rename ? controller.drafts.get(view.rename.id) ?? "" : ""}
        bind:renameButton
        bind:height={headerHeight}
        {onBack}
        onToggleRename={() =>
        {
            void controller.toggleRename();
        }}
        onEditRename={value =>
        {
            if (view.rename)
            {
                controller.editControl(view.rename.id, value);
            }
        }}
        onComposeRename={active =>
        {
            if (view.rename)
            {
                controller.controllerFor(view.rename.id).compose(active);
            }
        }}
        onSubmitRename={() =>
        {
            if (view.rename)
            {
                void controller.submit(view.rename.id);
            }
        }}
        onInvokeAction={action =>
        {
            void controller.invokeAction(action);
        }}
    />
    {#if view.setup}
        <main class="conversation-onboarding">
            <ScrollArea class="conversation-onboarding-scroll">
                <div class="conversation-onboarding-body">
                    {#key view.binding}
                        <ConversationEmpty
                            {view}
                            {presentation}
                            {extensionId}
                            {resourceOrigin}
                            active={$uiActivity.visible && $uiActivity.focused}
                            {root}
                            onInvokeAction={action =>
                            {
                                void controller.invokeAction(action);
                            }}
                        />
                    {/key}
                </div>
            </ScrollArea>
        </main>
    {:else}
        <div class="transcript">
            <ScrollArea
                bind:viewport
                class="conversation-scroll"
                onscroll={() => scroller.handleScroll()}
                ondragend={() => scroller.pauseFollowing(true)}
                onpointerdown={event =>
                {
                    if (
                        event.pointerType === "touch"
                        || (event.target instanceof Element && event.target.closest(".scroll-track"))
                    )
                    {
                        scroller.pauseFollowing();
                    }
                }}
                onpointerup={event =>
                {
                    if (
                        event.pointerType === "touch"
                        || (event.target instanceof Element && event.target.closest(".scroll-track"))
                    )
                    {
                        scroller.pauseFollowing(true);
                    }
                }}
                onwheel={event =>
                {
                    if (event.deltaY !== 0)
                    {
                        scroller.pauseFollowing(event.deltaY > 0);
                    }
                }}
                viewportProps={{
                    onkeydown: event =>
                    {
                        if (
                            !event.defaultPrevented && !isCompositionKey(event)
                            && (["ArrowUp", "PageUp", "Home"].includes(event.key)
                                || (event.key === " " && event.shiftKey))
                        )
                        {
                            scroller.pauseFollowing();
                        }
                        else if (
                            !event.defaultPrevented && !isCompositionKey(event)
                            && ["ArrowDown", "PageDown", "End", " "].includes(event.key)
                        )
                        {
                            scroller.pauseFollowing(true);
                        }
                    }
                }}
            >
                <div
                    bind:this={messagesElement}
                    class={["messages", {
                        empty: view.transcript.count === 0 && !error && !controller.historyError
                            && !controller.operationErrorText
                    }]}
                >
                    {#if view.transcript.count === 0 && !error && !controller.historyError
    && !controller.operationErrorText && !view.loading}
                        <ConversationEmpty
                            {view}
                            {presentation}
                            {extensionId}
                            {resourceOrigin}
                            onInvokeAction={action =>
                            {
                                void controller.invokeAction(action);
                            }}
                        />
                    {/if}
                    <div class="message-log">
                        {#snippet messageRow(message: ConversationTurn["messages"][number])}
                            <ConversationMessageRow
                                {message}
                                result={controller.content.get(
                                    JSON.stringify([message.id, message.document.id, message.document.revision])
                                )}
                                snapshot={controller.displayed.get(controller.displayKey(message.document.id))}
                                {presentation}
                                streaming={view.working && message.id === timeline.lastAssistant}
                                highlighted={scroller.highlightedQuestion === message.id}
                                {scope}
                                {viewport}
                                {revision}
                                {busy}
                                onRead={async request => controller.lane.read(request)}
                                onRetry={id => controller.lane.retry(id)}
                                {onOpenLocalFile}
                            />
                        {/snippet}
                        {#snippet activityRecord(turn: ConversationTurn)}
                            {const active = $derived(view.working && turn.id === timeline.latest?.id)}
                            {const attention = $derived(turn.activity.some(message => Boolean(message.interrupted)))}
                            {const disclosure = $derived(controller.disclosures.get(turn.id))}
                            <!-- Empty records remain mounted only for the working row's exit transition. -->
                            <ConversationActivity
                                durationMs={turn.durationMs}
                                working={active || turn.activity.length === 0}
                                {attention}
                                expanded={disclosure?.working === active && disclosure.attention === attention
                                ? disclosure.open
                                : undefined}
                                onToggle={open => controller.setDisclosure(turn.id, active, attention, open)}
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
                                    following={scroller.followingLatest}
                                    onRange={rows => controller.setVisibleRange(turn.id, rows)}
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
                            smoothFollow={view.working}
                            {viewport}
                            following={scroller.followingLatest}
                            onRange={rows => controller.setVisibleRange("transcript", rows)}
                        >
                            {#snippet children(row: ConversationRow)}
                                {#if row.kind === "activity"}{@render activityRecord(row.turn)}
                                {:else}{@render messageRow(row.message)}{/if}
                            {/snippet}
                        </ConversationRows>
                        {#if view.working && !timeline.latest}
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
                        {#if controller.operationErrorText}
                            <article data-role="system" data-severity="error" role="alert">
                                <div class="message-heading" aria-hidden="true">
                                    <InfoIcon size={14} strokeWidth={1.7} />
                                </div>
                                <p>{controller.operationErrorText}</p>
                            </article>
                        {/if}
                        {#if controller.historyError}
                            <article data-role="system" data-severity="error" role="alert">
                                <div class="message-heading" aria-hidden="true">
                                    <InfoIcon size={14} strokeWidth={1.7} />
                                </div>
                                <p>{controller.historyError}</p>
                            </article>
                        {/if}
                    </div>
                </div>
            </ScrollArea>
            <ConversationNavigation
                anchors={timeline.anchors}
                current={scroller.scrollMode.kind === "question" ? scroller.scrollMode.id : scroller.currentQuestion}
                onJump={id => scroller.jumpToQuestion(id)}
            />
            <div class="latest-position">
                {#if scroller.showJumpToLatest}
                    <span class="latest-surface" transition:_latestTransition>
                        <Button
                            class="latest-message"
                            onclick={() => scroller.jumpToLatest()}
                            aria-label={localization.text({ message: "conversation-latest" })}
                            title={localization.text({ message: "conversation-latest" })}
                        >
                            <ArrowDownIcon size={19} strokeWidth={1.7} />
                        </Button>
                    </span>
                {/if}
            </div>
        </div>
        <footer bind:clientHeight={scroller.composerHeight}>
            <ConversationPermissions
                permissions={view.permissions}
                authority={controller.authority()}
                {presentation}
                {root}
                motionAvailable={$motionAvailable}
                bind:height={permissionHeight}
                onSelectPermission={(requestId, optionId) =>
                {
                    void controller.send({
                        kind: "permissionSelected",
                        binding: view.binding,
                        request_id: requestId,
                        option_id: optionId
                    });
                }}
            />
            {#if controller.commandCompletions.length}
                <div
                    class="command-completions"
                    role="listbox"
                    aria-label={localization.text({ message: "conversation-commands" })}
                >
                    <ScrollArea class="command-completions-scroll">
                        <div class="command-completions-list">
                            {#each controller.commandCompletions as value, index (value)}
                                <button
                                    type="button"
                                    role="option"
                                    aria-selected={index === controller.completionIndex}
                                    onmousedown={event => event.preventDefault()}
                                    onclick={() => controller.completeCommand(value)}
                                >
                                    {value}
                                </button>
                            {/each}
                        </div>
                    </ScrollArea>
                </div>
            {/if}
            {#if controller.disabledReasonText}
                <p class="composer-disabled-reason" role="status">{controller.disabledReasonText}</p>
            {/if}
            {#key `${routeId}:${view.binding}:${view.composer.id}`}
                {const owner = $derived(controller.controllers.get(view.composer.id))}
                {#if owner}
                    <Composer
                        parts={controller.composerParts}
                        maxChars={view.composer.maxChars}
                        bind:editor={composerInput}
                        placeholder={presentation.text(view.composer.placeholder, localization.locale)}
                        sendLabel={controller.composerAction
                        ? presentation.text(controller.composerAction.title, localization.locale)
                        : ""}
                        sendEnabled={controller.composerAction?.enabled ?? true}
                        stopLabel={controller.stopAction
                        ? presentation.text(controller.stopAction.title, localization.locale)
                        : ""}
                        canStop={controller.canStop}
                        onChange={parts => controller.editComposerParts(parts)}
                        onSubmit={() =>
                        {
                            void controller.submit(view.composer.id);
                        }}
                        onStop={controller.stopAction
                        ? () =>
                        {
                            void controller.stop();
                        }
                        : undefined}
                        onCompose={active => owner.compose(active)}
                        onInsertFiles={(files, insert) => owner.insertFiles(files, insert)}
                        attachmentError={controller.composerError}
                        onAttachmentError={failure => owner.reportError(failure)}
                        {onPickFiles}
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
                                        : {
                                            error: operationErrorText(
                                                operationFailure(event.error, "attachmentUnavailable"),
                                                localization.locale,
                                                value => localization.text(value)
                                            ),
                                            x: event.x,
                                            y: event.y
                                        }
                                );
                            }
                        })}
                        onKeyDown={event =>
                        {
                            if (controller.commandCompletions.length && !isCompositionKey(event))
                            {
                                if (event.key === "ArrowUp" || event.key === "ArrowDown")
                                {
                                    event.preventDefault();
                                    const count = controller.commandCompletions.length;
                                    controller.completionIndex = (controller.completionIndex + (event.key === "ArrowDown" ? 1 : -1) + count)
                                        % count;
                                    return;
                                }
                                if (event.key === "Tab")
                                {
                                    event.preventDefault();
                                    const completion = controller.commandCompletions[controller.completionIndex]
                                        ?? controller.commandCompletions[0];
                                    if (completion)
                                    {
                                        controller.completeCommand(completion);
                                    }
                                    return;
                                }
                            }
                            controller.recallInput(event);
                        }}
                    >
                        {#snippet context()}
                            <ConversationContextBar
                                selects={view.selects}
                                metadata={view.metadata}
                                {presentation}
                                active={$uiActivity.visible && $uiActivity.focused}
                                {root}
                                motionAvailable={$motionAvailable}
                                bind:open={controller.contextOpen}
                                onSelect={(controlId, value) =>
                                {
                                    void controller.choose(controlId, value);
                                }}
                            />
                        {/snippet}
                    </Composer>
                {/if}
            {/key}
        </footer>
    {/if}
</section>

<style>
.command-completions { position: absolute; inset-inline: 0; bottom: calc(100% + var(--space-2)); z-index: var(--z-conversation-completions, 16); display: flex; flex-direction: column; min-height: 0; padding: .25rem; background: var(--surface-popup); border: 1px solid var(--border-subtle); border-radius: var(--control-radius); box-shadow: var(--shadow-popup); }
:global(.command-completions-scroll) { flex: 0 1 auto; max-height: 10rem; }
.command-completions-list { display: flex; flex-direction: column; }
.command-completions button { width: 100%; text-align: start; padding: .4rem .6rem; background: transparent; border: 0; color: var(--text-primary); font: inherit; border-radius: var(--control-radius); }
@media (hover: hover) and (pointer: fine) {
  .command-completions button:hover { background: var(--surface-hovered); }
}
.command-completions button[aria-selected="true"] { background: var(--surface-selected); }
.composer-disabled-reason { margin: 0; padding-inline: .25rem; color: var(--text-secondary); font-size: var(--font-meta); line-height: 1.4; }

.transcript { grid-column: 1; grid-row: 2 / 4; margin-bottom: .5rem; position: relative; display: flex; min-width: 0; min-height: 0; background: var(--surface-window); padding-inline: 0; }
.latest-position { position: absolute; inset-inline: 0; bottom: calc(var(--composer-clearance) + var(--permission-clearance, 0px) + .625rem); height: 2rem; display: flex; align-items: center; justify-content: center; pointer-events: none; }
.latest-surface { display: inline-flex; border: 1px solid var(--border-subtle); border-radius: 50%; background: var(--surface-popup); box-shadow: var(--shadow-popup); }
.latest-position :global(button) { pointer-events: auto; width: 2rem; height: 2rem; min-height: 0; padding: 0; border: 0; border-radius: 50%; color: var(--text-secondary); }
.conversation { --composer-radius: 18px; --conversation-inset: max(4.75rem, calc((100% - 44rem) / 2)); display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; width: 100%; height: 100%; min-height: 0; overflow: hidden; border-radius: var(--radius-window); background: var(--surface-window); color: var(--text-primary); }
.conversation :global(.conversation-scroll) { flex: 1; min-height: 0; padding-inline: 0; margin-bottom: var(--composer-radius); }
.conversation :global(.conversation-scroll > .scroll-viewport) { scroll-padding-bottom: calc(var(--composer-clearance) + 1rem - var(--composer-radius)); }
.conversation :global(.conversation-scroll > .scroll-track) { inset-inline-end: 2.75rem; }
/* Rounded composer edges extend slightly beyond the reading column for optical alignment. */
.messages, footer { box-sizing: border-box; width: calc(100% - 2 * var(--conversation-inset)); margin-inline: auto; }
footer { position: relative; grid-column: 1; grid-row: 3; z-index: 1; flex-shrink: 1; min-height: 0; width: calc(100% - 2 * var(--conversation-inset) + 12px); padding: .75rem 0 0; margin-bottom: .5rem; display: flex; flex-direction: column; gap: .6rem; }
.messages { box-sizing: border-box; display: flex; flex-direction: column; gap: 1rem; padding: 1.25rem 0 calc(var(--composer-clearance) + 1rem - var(--composer-radius)); }
.message-log { display: flex; flex-direction: column; gap: 1rem; opacity: 1; }
.message-log :global(article[data-role="assistant"] + article[data-role="user"]) { margin-top: .75rem; }
.messages.empty { min-height: 14rem; justify-content: center; }
.conversation-onboarding { grid-row: 2 / 4; min-height: 0; display: flex; flex-direction: column; }
.conversation :global(.conversation-onboarding-scroll) { flex: 1; min-height: 0; padding-inline: 0; }
.conversation-onboarding-body { box-sizing: border-box; flex: 1 0 auto; display: flex; flex-direction: column; padding: 3.5rem 1.25rem 3rem; }
.conversation-onboarding :global(.conversation-empty) { flex-shrink: 0; width: min(100%, 24rem); margin: 0 auto; }
/* Scope prose typography to plain message bodies so nested code blocks keep monospace sizing. */
.messages :global(.message-body > .text-preview > .text-document) { font-family: inherit; font-size: var(--font-row); line-height: 1.65; }
.message-log article[data-role="system"] { position: relative; min-width: 0; padding: .25rem 0; padding-inline-start: 1.75rem; border-inline-start: 2px solid var(--border-subtle); color: var(--text-secondary); }
.message-log article[data-role="system"][data-severity="error"] { color: var(--text-danger); border-inline-start: 2px solid currentColor; }
.message-log .message-heading { position: absolute; inset-inline-start: .25rem; top: .25rem; display: grid; place-items: center; width: 1.125rem; height: 1.125rem; color: currentColor; }
p { overflow-wrap: anywhere; }
@media (max-width: 480px) { .messages { padding-top: 1rem; } }
</style>
