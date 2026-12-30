<script lang="ts">
import { LinkPreview } from "bits-ui";
import { createAttachmentKey } from "svelte/attachments";
import { tick } from "svelte";
import { fade } from "svelte/transition";

import { localization } from "../../localization/state.svelte";
import InfoIcon from "../icons/InfoIcon.svelte";
import { duration } from "../motion/tokens";
import Button from "../ui/Button.svelte";
import CopyButton from "../ui/CopyButton.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import Select from "../ui/Select.svelte";
import { popupMotion } from "../ui/popup-motion";
import ConversationConfigControl from "./ConversationConfigControl.svelte";
import { groupConversationControls } from "./conversation-config";

import type { ConversationSelect } from "../../generated/ConversationSelect";
import type { ViewMetadata } from "../../generated/ViewMetadata";
import type { TextPresentation } from "../../localization/TextPresentation";

let {
    selects,
    metadata,
    presentation,
    active,
    root,
    motionAvailable,
    open = $bindable(false),
    onSelect
}: {
    selects: readonly ConversationSelect[];
    metadata: readonly ViewMetadata[];
    presentation: TextPresentation;
    active: boolean;
    root: HTMLElement | undefined;
    motionAvailable: boolean;
    open?: boolean;
    onSelect: (controlId: string, value: string) => void;
} = $props();
const popupKey = createAttachmentKey();

const controlGroups = $derived(groupConversationControls(selects));
const selectRefs: Record<string, Select | undefined> = {};
const configControlRefs: Record<string, ConversationConfigControl | undefined> = {};
let pendingFocusGroup: { controlId: string; value: string; wasSingle: boolean; } | null = null;

function _refForGroup(key: string, single: boolean): Select | ConversationConfigControl | undefined
{
    return single ? selectRefs[key] : configControlRefs[key];
}

function _handleControlSelect(
    group: (typeof controlGroups)[number],
    controlId: string,
    value: string
): void
{
    if (_refForGroup(group.key, group.singleDropdown !== null)?.hasFocus())
    {
        pendingFocusGroup = {
            controlId,
            value,
            wasSingle: group.singleDropdown !== null
        };
    }
    onSelect(controlId, value);
}

$effect(() =>
{
    const groups = controlGroups;
    const activeKeys = new Set(groups.map(item => item.key));
    for (const key of Object.keys(selectRefs))
    {
        if (!activeKeys.has(key) || !selectRefs[key])
        {
            delete selectRefs[key];
        }
    }
    for (const key of Object.keys(configControlRefs))
    {
        if (!activeKeys.has(key) || !configControlRefs[key])
        {
            delete configControlRefs[key];
        }
    }
    const tracked = pendingFocusGroup;
    if (!tracked)
    {
        return;
    }
    const nextGroup = groups.find(item => item.controls.some(control => control.id === tracked.controlId));
    if (!nextGroup)
    {
        pendingFocusGroup = null;
        return;
    }
    const nowSingle = nextGroup.singleDropdown !== null;
    if (nowSingle === tracked.wasSingle)
    {
        const matchedControl = nextGroup.controls.find(control => control.id === tracked.controlId);
        if (!matchedControl || matchedControl.selectedValue === tracked.value)
        {
            pendingFocusGroup = null;
        }
        return;
    }
    pendingFocusGroup = null;
    const activeElement = document.activeElement;
    const activeRef = _refForGroup(nextGroup.key, nowSingle);
    const previousRef = _refForGroup(nextGroup.key, tracked.wasSingle);
    const transferableFocus = !activeElement
        || !activeElement.isConnected
        || activeElement === document.body
        || activeElement === document.documentElement
        || Boolean(activeRef?.hasFocus())
        || Boolean(previousRef?.hasFocus());
    let rafId: number | null = null;
    let cancelled = false;
    if (transferableFocus)
    {
        const focusCurrentTrigger = (): boolean =>
            Boolean(_refForGroup(nextGroup.key, nextGroup.singleDropdown !== null)?.focusTrigger());
        void tick().then(() =>
        {
            if (cancelled || focusCurrentTrigger())
            {
                return;
            }
            rafId = requestAnimationFrame(() =>
            {
                rafId = null;
                if (!cancelled)
                {
                    focusCurrentTrigger();
                }
            });
        });
    }
    return () =>
    {
        cancelled = true;
        if (rafId !== null)
        {
            cancelAnimationFrame(rafId);
            rafId = null;
        }
    };
});
</script>

<div class="conversation-status-bar">
    <dl class="conversation-summary">
        {#each controlGroups as group (group.key)}
            {const single = $derived(group.singleDropdown)}
            {const primary = $derived(group.primary)}
            {#if primary}
                <div data-group-key={group.key}>
                    <dt>{presentation.text(primary.title, localization.locale)}</dt>
                    <dd>
                        {#if single}
                            <Select
                                bind:this={selectRefs[group.key]}
                                alignLabel
                                value={single.selectedValue}
                                label={presentation.text(single.title, localization.locale)}
                                options={single.options.map(option => ({
                                    value: option.value,
                                    label: presentation.text(option.title, localization.locale),
                                    group: option.group ? presentation.text(option.group, localization.locale) : undefined
                                }))}
                                disabled={!single.enabled}
                                onChange={value => _handleControlSelect(group, single.id, value)}
                            />
                        {:else}
                            <ConversationConfigControl
                                bind:this={configControlRefs[group.key]}
                                controls={group.controls}
                                {presentation}
                                {active}
                                onSelect={(controlId, value) => _handleControlSelect(group, controlId, value)}
                            />
                        {/if}
                    </dd>
                </div>
            {/if}
        {/each}
    </dl>
    {#if metadata.length}
        <span
            class="context-presence"
            transition:fade={{ duration: root && motionAvailable ? duration(root, "--motion-enter") : 0 }}
        >
            <LinkPreview.Root
                bind:open
                openDelay={350}
                closeDelay={150}
                ignoreNonKeyboardFocus
            >
                <LinkPreview.Trigger aria-label={localization.text({ message: "view-details" })}>
                    {#snippet child({ props })}
                        <Button
                            {...props}
                            class="context-details-trigger"
                            onclick={() =>
                            {
                                open = !open;
                            }}
                        >
                            <InfoIcon size={16} />
                        </Button>
                    {/snippet}
                </LinkPreview.Trigger>
                {#if active}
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
                                    {#each metadata as entry, index (index)}
                                        {const value = $derived(presentation.text(entry.value, localization.locale))}
                                        {const lines = $derived(value.split("\n").filter(line => line.trim()))}
                                        <div>
                                            <dt>{presentation.text(entry.title, localization.locale)}</dt>
                                            <dd class={{ "with-tone": Boolean(entry.tone) }}>
                                                {#if entry.tone}
                                                    <span
                                                        class="metadata-tone"
                                                        data-tone={entry.tone}
                                                        aria-hidden="true"
                                                    ></span>
                                                {/if}
                                                {#if lines.length > 1}
                                                    <ul class="metadata-values">
                                                        {#each lines as line, lineIndex (lineIndex)}
                                                            <li>{line}</li>
                                                        {/each}
                                                    </ul>
                                                {:else}
                                                    <span class="metadata-value">{lines[0] ?? ""}</span>
                                                {/if}
                                                {#if entry.copyable}
                                                    <CopyButton
                                                        read={async () => Promise.resolve(value)}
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
            </LinkPreview.Root>
        </span>
    {/if}
</div>

<style>
.context-presence { display: inline-flex; flex-shrink: 0; }
.conversation-status-bar { display: flex; align-items: center; gap: .5rem; min-width: 0; width: 100%; min-height: 1.75rem; }
.conversation-summary { min-width: 0; flex: 1; display: flex; align-items: center; gap: .375rem; margin: 0; color: var(--text-secondary); font-size: .75rem; overflow: hidden; }
.conversation-summary > div { display: flex; align-items: center; min-width: 0; max-width: 44ch; }
.conversation-summary > div:has(:global(.select-trigger)) { flex: 0 1 auto; min-width: 4rem; max-width: min(16rem, 100%); }
.conversation-summary > div:has(:global(.select-trigger)) dd { width: 100%; }
.conversation-summary :global(.select-trigger) { width: auto; max-width: 100%; height: 1.75rem; min-height: 1.75rem; padding: .15rem .4375rem; gap: .375rem; border-color: transparent; --control-surface: transparent; --control-surface-hover: var(--surface-hovered); --control-surface-pressed: var(--surface-hovered); font-size: inherit; color: var(--text-primary); }
.conversation-summary :global(.select-trigger[aria-expanded="true"]) { background: var(--surface-hovered); }
.conversation-summary dd { min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-summary dt { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; border: 0; }
.conversation-status-bar :global(.context-details-trigger) { display: grid; place-items: center; cursor: pointer; width: 1.75rem; height: 1.75rem; min-height: 1.75rem; padding: 0; flex-shrink: 0; border-radius: 50%; color: var(--text-secondary); }
:global(.conversation-details) { z-index: 20; width: min(28rem, calc(100vw - 24px)); display: flex; flex-direction: column; max-height: min(32rem, var(--bits-link-preview-content-available-height)); overflow: hidden; padding: 0; --scrollbar-size: 10px; font-size: var(--font-meta); transform: translateY(0) scale(1); transform-origin: var(--bits-link-preview-content-transform-origin); }
:global(.conversation-details[data-state="closed"]) { opacity: 0; transform: translateY(4px) scale(0.97); }
:global(.conversation-details-scroll) { padding-inline-end: 0; }
:global(.conversation-details-scroll > .scroll-viewport > .scroll-content) { padding: 1rem; }
:global(.conversation-details-scroll > .scroll-track) { inset-inline-end: 2px; padding: .5rem 0; }
:global(.conversation-details h2) { margin: 0 0 .85rem; color: var(--text-primary); font-size: var(--font-control); font-weight: 600; }
.conversation-context { display: flex; flex-direction: column; gap: .85rem; margin: 0; color: var(--text-secondary); }
.conversation-context > div { display: flex; flex-direction: column; gap: .25rem; min-width: 0; }
.metadata-values { flex: 0 1 auto; min-width: 0; display: flex; flex-direction: column; gap: .5rem; margin: 0; padding-inline-start: 1rem; list-style-type: disc; white-space: normal; }
.metadata-values li { padding-inline-start: .15rem; }
.metadata-values li::marker { color: var(--text-tertiary); font-size: .75em; }
.conversation-context dt { color: var(--text-tertiary); font-size: .7rem; }
.conversation-context dd { display: flex; align-items: flex-start; gap: .25rem; min-width: 0; margin: 0; color: var(--text-primary); line-height: 1.45; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
.conversation-context dd.with-tone { gap: .45rem; }
.metadata-value { flex: 0 1 auto; min-width: 0; white-space: pre-wrap; }
.conversation-context dd :global(.copy-control) { flex-shrink: 0; height: 1.45em; height: 1lh; }
</style>
