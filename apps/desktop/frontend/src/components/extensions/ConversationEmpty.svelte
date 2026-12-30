<script lang="ts">
import { untrack } from "svelte";

import { localization } from "../../localization/state.svelte";
import { isCompositionKey } from "../../ui/keyboard";
import ArrowRightIcon from "../icons/ArrowRightIcon.svelte";
import MessageCircleIcon from "../icons/MessageCircleIcon.svelte";
import PlusIcon from "../icons/PlusIcon.svelte";
import ActionSymbol from "./ActionSymbol.svelte";
import ViewItemIcon from "./ViewItemIcon.svelte";

import type { Action } from "../../generated/Action";
import type { ConversationView } from "../../generated/ConversationView";
import type { ViewSetupItem } from "../../generated/ViewSetupItem";
import type { TextPresentation } from "../../localization/TextPresentation";

interface SetupEntry
{
    id: string;
    action: Action;
}

interface RecentEntry
{
    item: ViewSetupItem;
    action: Action;
}

const {
    view,
    presentation,
    extensionId = "",
    resourceOrigin = "",
    active = true,
    root = null,
    onInvokeAction
}: {
    view: ConversationView;
    presentation: TextPresentation;
    extensionId?: string;
    resourceOrigin?: string;
    active?: boolean;
    root?: HTMLElement | null;
    onInvokeAction: (action: Action) => void;
} = $props();

const recentHeadingId = $props.id();

const primaryAction = $derived(
    view.setup ? view.actions.find(action => action.id === view.setup?.primaryActionId) ?? null : null
);
const secondaryActions = $derived(
    view.setup
        ? view.setup.secondaryActionIds
            .map(id => view.actions.find(candidate => candidate.id === id))
            .filter((action): action is Action => Boolean(action))
        : []
);
const recentSection = $derived(view.setup?.recentSection ?? null);
const recentEntries = $derived<RecentEntry[]>(
    recentSection
        ? recentSection.items
            .map(item =>
            {
                const action = view.actions.find(candidate => candidate.id === item.actionId && candidate.enabled);
                return action ? { item, action } : null;
            })
            .filter((entry): entry is RecentEntry => Boolean(entry))
        : []
);
const setupEntries = $derived<SetupEntry[]>([
    ...(primaryAction ? [{ id: primaryAction.id, action: primaryAction }] : []),
    ...secondaryActions.map(action => ({ id: action.id, action })),
    ...recentEntries.map(entry => ({ id: entry.action.id, action: entry.action }))
]);
const enabledEntries = $derived(setupEntries.filter(entry => entry.action.enabled));

let selectedActionId = $state<string | null>(null);
let menuRef = $state<HTMLDivElement | null>(null);
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const rowRefs = new Map<string, HTMLButtonElement>();

const selectedEntry = $derived(
    enabledEntries.find(entry => entry.id === selectedActionId) ?? enabledEntries[0] ?? null
);

$effect(() =>
{
    const hasSetup = Boolean(view.setup);
    const activeNow = active;
    const targetId = selectedEntry?.id ?? null;
    if (!hasSetup || !targetId)
    {
        selectedActionId = null;
        return;
    }
    if (!activeNow)
    {
        return;
    }
    untrack(() =>
    {
        const focusVacant = document.activeElement === document.body
            || (root !== null && document.activeElement === root);
        if (focusVacant)
        {
            const node = rowRefs.get(targetId);
            if (node)
            {
                node.focus({ preventScroll: true });
            }
        }
    });
});

function _rowAttachment(node: HTMLButtonElement): () => void
{
    const id = node.dataset.actionId;
    if (id)
    {
        rowRefs.set(id, node);
    }
    return () =>
    {
        if (id && rowRefs.get(id) === node)
        {
            rowRefs.delete(id);
        }
    };
}

function _onWindowKeyDown(event: KeyboardEvent): void
{
    if (!view.setup || !active || event.defaultPrevented || isCompositionKey(event))
    {
        return;
    }
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey)
    {
        return;
    }
    const target = event.target instanceof Node ? event.target : null;
    const insideMenu = target !== null && menuRef !== null && menuRef.contains(target);
    const vacantFocus = target === null
        || target === document.body
        || target === document.documentElement
        || (root !== null && target === root);
    if (!insideMenu && !vacantFocus)
    {
        return;
    }
    if (event.key === "Enter" || event.key === " ")
    {
        if (event.repeat)
        {
            event.preventDefault();
            return;
        }
        if (vacantFocus && selectedEntry)
        {
            event.preventDefault();
            onInvokeAction(selectedEntry.action);
        }
        return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key) || enabledEntries.length === 0)
    {
        return;
    }
    event.preventDefault();
    const currentIndex = selectedEntry
        ? enabledEntries.findIndex(entry => entry.id === selectedEntry.id)
        : 0;
    let nextIndex = Math.max(0, currentIndex);
    if (event.key === "Home")
    {
        nextIndex = 0;
    }
    else if (event.key === "End")
    {
        nextIndex = enabledEntries.length - 1;
    }
    else if (event.key === "ArrowDown")
    {
        nextIndex = (nextIndex + 1) % enabledEntries.length;
    }
    else if (event.key === "ArrowUp")
    {
        nextIndex = (nextIndex - 1 + enabledEntries.length) % enabledEntries.length;
    }
    const targetEntry = enabledEntries[nextIndex];
    if (!targetEntry)
    {
        return;
    }
    selectedActionId = targetEntry.id;
    const node = rowRefs.get(targetEntry.id);
    if (node)
    {
        node.focus({ preventScroll: true });
        node.scrollIntoView({ block: "nearest" });
    }
}
</script>

<svelte:window onkeydown={_onWindowKeyDown} />

<div class="conversation-empty">
    <span class="empty-mark" aria-hidden="true">
        <ViewItemIcon icon={view.icon} {extensionId} {resourceOrigin}>
            {#snippet fallback()}<MessageCircleIcon size={28} strokeWidth={1.4} />{/snippet}
        </ViewItemIcon>
    </span>
    <h2>
        {#if view.setup}{presentation.text(view.setup.title, localization.locale)}
        {:else}{localization.text({ message: "conversation-empty-title" })}{/if}
    </h2>
    {#if view.setup}
        <div class="setup-stack">
            <div
                bind:this={menuRef}
                class="setup-menu"
                role="listbox"
                aria-label={presentation.text(view.setup.title, localization.locale)}
            >
                {#if primaryAction || secondaryActions.length > 0}
                    <div class="setup-card" role="presentation">
                        {#if primaryAction}
                            {const selected = $derived(selectedEntry?.id === primaryAction.id)}
                            {const primaryTitle = $derived(presentation.text(primaryAction.title, localization.locale))}
                            <button
                                type="button"
                                role="option"
                                aria-selected={selected}
                                tabindex={selected ? 0 : -1}
                                class="setup-row setup-start"
                                data-action-id={primaryAction.id}
                                disabled={!primaryAction.enabled}
                                {@attach _rowAttachment}
                                onfocus={() =>
                                {
                                    selectedActionId = primaryAction.id;
                                }}
                                onclick={() => onInvokeAction(primaryAction)}
                            >
                                <span class="setup-row-icon" aria-hidden="true">
                                    {#if primaryAction.icon}
                                        <ActionSymbol name={primaryAction.icon} plain />
                                    {:else}
                                        <PlusIcon size={15} strokeWidth={1.75} />
                                    {/if}
                                </span>
                                <span class="setup-action-label" title={primaryTitle}>{primaryTitle}</span>
                                <ArrowRightIcon size={14} class="setup-row-arrow" />
                            </button>
                        {/if}
                        {#each secondaryActions as action (action.id)}
                            {const selected = $derived(selectedEntry?.id === action.id)}
                            {const actionTitle = $derived(presentation.text(action.title, localization.locale))}
                            <button
                                type="button"
                                role="option"
                                aria-selected={selected}
                                tabindex={selected ? 0 : -1}
                                class="setup-row setup-history"
                                data-action-id={action.id}
                                disabled={!action.enabled}
                                {@attach _rowAttachment}
                                onfocus={() =>
                                {
                                    selectedActionId = action.id;
                                }}
                                onclick={() => onInvokeAction(action)}
                            >
                                <span class="setup-row-icon" aria-hidden="true">
                                    {#if action.icon}
                                        <ActionSymbol name={action.icon} plain />
                                    {:else}
                                        <MessageCircleIcon size={15} strokeWidth={1.75} />
                                    {/if}
                                </span>
                                <span class="setup-action-label" title={actionTitle}>{actionTitle}</span>
                                <ArrowRightIcon size={14} class="setup-row-arrow" />
                            </button>
                        {/each}
                    </div>
                {/if}
                {#if recentSection && recentEntries.length > 0}
                    <div class="setup-recent" role="group" aria-labelledby={recentHeadingId}>
                        <div id={recentHeadingId} class="setup-section-heading" role="presentation">
                            {presentation.text(recentSection.title, localization.locale)}
                        </div>
                        <div class="setup-card" role="presentation">
                            {#each recentEntries as entry (entry.item.actionId)}
                                {const selected = $derived(selectedEntry?.id === entry.item.actionId)}
                                {const itemTitle = $derived(presentation.text(entry.item.title, localization.locale))}
                                <button
                                    type="button"
                                    role="option"
                                    aria-selected={selected}
                                    tabindex={selected ? 0 : -1}
                                    class="setup-row setup-recent-item"
                                    data-action-id={entry.item.actionId}
                                    {@attach _rowAttachment}
                                    onfocus={() =>
                                    {
                                        selectedActionId = entry.item.actionId;
                                    }}
                                    onclick={() => onInvokeAction(entry.action)}
                                >
                                    <span class="setup-row-icon setup-recent-icon" aria-hidden="true">
                                        <MessageCircleIcon size={15} strokeWidth={1.75} />
                                    </span>
                                    <span class="setup-recent-title" title={itemTitle}>{itemTitle}</span>
                                    <ArrowRightIcon size={14} class="setup-row-arrow" />
                                </button>
                            {/each}
                        </div>
                    </div>
                {/if}
            </div>
            {#if recentEntries.length === 0 && view.setup.recentLoading}
                <div class="setup-recent-loading" aria-busy="true">
                    <div class="setup-section-heading">
                        {presentation.text(view.setup.recentLoading, localization.locale)}
                    </div>
                    <div class="setup-card setup-skeleton-card" aria-hidden="true">
                        <div class="setup-skeleton-row" style:--skeleton-width="64%" style:--skeleton-delay="0ms">
                            <span class="setup-skeleton-dot"></span>
                            <span class="setup-skeleton-bar"></span>
                        </div>
                        <div class="setup-skeleton-row" style:--skeleton-width="52%" style:--skeleton-delay="60ms">
                            <span class="setup-skeleton-dot"></span>
                            <span class="setup-skeleton-bar"></span>
                        </div>
                        <div class="setup-skeleton-row" style:--skeleton-width="58%" style:--skeleton-delay="120ms">
                            <span class="setup-skeleton-dot"></span>
                            <span class="setup-skeleton-bar"></span>
                        </div>
                    </div>
                </div>
            {/if}
        </div>
    {/if}
</div>

<style>
.conversation-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  width: 100%;
  max-width: 24rem;
  margin: 1.5rem auto;
}
.empty-mark {
  --icon-size: 1.75rem;
  display: grid;
  place-items: center;
  width: 3.25rem;
  height: 3.25rem;
  border: 1px solid var(--border-subtle);
  border-radius: 14px;
  color: var(--text-secondary);
  background: var(--surface-form);
  box-shadow: 0 1px 2px rgb(0 0 0 / 4%);
  margin-bottom: .75rem;
}
.conversation-empty h2 {
  margin: 0;
  font-size: .9375rem;
  font-weight: 600;
  letter-spacing: -.01em;
  color: var(--text-primary);
}
.setup-stack {
  display: flex;
  flex-direction: column;
  gap: 1rem;
  width: 100%;
  margin-top: 1.25rem;
  text-align: start;
}
.setup-menu {
  display: flex;
  flex-direction: column;
  gap: 1rem;
  width: 100%;
}
.setup-card {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 4px;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-row);
  background: var(--surface-form);
  box-shadow: 0 1px 2px rgb(0 0 0 / 3%);
}
.setup-row {
  display: flex;
  align-items: center;
  gap: .625rem;
  width: 100%;
  min-height: 2.375rem;
  padding: .5rem .75rem;
  border: 0;
  border-radius: calc(var(--radius-row) - 4px);
  background: transparent;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--font-meta);
  text-align: start;
  cursor: pointer;
}
.setup-row:hover:not(:disabled, [aria-disabled="true"]) {
  background: transparent;
}
@media (hover: hover) and (pointer: fine) {
  .setup-row:hover:not(:disabled, [aria-disabled="true"], [aria-selected="true"]) {
    background: var(--surface-hovered);
  }
}
.setup-row[aria-selected="true"],
.setup-row[aria-selected="true"]:hover:not(:disabled, [aria-disabled="true"]) {
  background: var(--surface-selected);
}
.setup-row:active:not(:disabled) {
  background: var(--surface-pressed);
}
.setup-row:focus,
.setup-row:focus-visible {
  outline: none;
}
.setup-row:disabled {
  opacity: .45;
  cursor: default;
}
.setup-row-icon {
  --action-symbol-size: .9375rem;
  display: grid;
  place-items: center;
  flex-shrink: 0;
  width: 1.125rem;
  height: 1.125rem;
  color: var(--text-secondary);
}
.setup-row-icon.setup-recent-icon {
  color: var(--text-tertiary);
}
.setup-row[aria-selected="true"] .setup-row-icon {
  color: var(--text-primary);
}
.setup-row[aria-selected="true"] .setup-row-icon.setup-recent-icon {
  color: var(--text-secondary);
}
@media (hover: hover) and (pointer: fine) {
  .setup-row:hover:not(:disabled) .setup-row-icon {
    color: var(--text-primary);
  }
  .setup-row:hover:not(:disabled) .setup-row-icon.setup-recent-icon {
    color: var(--text-secondary);
  }
}
.setup-action-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
}
.setup-row :global(.setup-row-arrow) {
  flex-shrink: 0;
  color: var(--text-tertiary);
  opacity: 0;
}
.setup-row[aria-selected="true"] :global(.setup-row-arrow) {
  color: var(--text-secondary);
  opacity: 1;
}
@media (hover: hover) and (pointer: fine) {
  .setup-row:hover:not(:disabled) :global(.setup-row-arrow) {
    color: var(--text-secondary);
    opacity: 1;
  }
}
.setup-recent {
  display: flex;
  flex-direction: column;
  gap: .375rem;
  animation: setup-recent-enter 160ms var(--motion-ease);
}
.setup-recent-loading {
  display: flex;
  flex-direction: column;
  gap: .375rem;
  opacity: 0;
  animation: setup-recent-enter 160ms var(--motion-ease) 150ms forwards;
}
@keyframes setup-recent-enter {
  from { opacity: 0; }
  to { opacity: 1; }
}
@keyframes setup-skeleton-dot-sweep {
  0% { transform: translateX(-100%); }
  24%, 100% { transform: translateX(100%); }
}
@keyframes setup-skeleton-bar-sweep {
  0%, 8% { transform: translateX(-100%); }
  74%, 100% { transform: translateX(100%); }
}
.setup-section-heading {
  padding-inline: .375rem;
  font-size: var(--font-control);
  font-weight: 500;
  color: var(--text-tertiary);
}
.setup-skeleton-card {
  --skeleton-base: color-mix(in srgb, var(--surface-raised) 96%, var(--text-primary) 4%);
  --skeleton-sheen: rgb(255 255 255 / 64%);
  pointer-events: none;
}
@media (prefers-color-scheme: dark) {
  .setup-skeleton-card {
    --skeleton-base: var(--surface-raised);
    --skeleton-sheen: rgb(255 255 255 / 16%);
  }
}
.setup-skeleton-row {
  display: flex;
  align-items: center;
  gap: .625rem;
  min-height: 2.375rem;
  padding: .5rem .75rem;
}
.setup-skeleton-dot,
.setup-skeleton-bar {
  position: relative;
  overflow: hidden;
  isolation: isolate;
  background: var(--skeleton-base);
}
.setup-skeleton-dot::after,
.setup-skeleton-bar::after {
  content: "";
  position: absolute;
  inset: 0;
  transform: translateX(-100%);
}
.setup-skeleton-dot {
  flex-shrink: 0;
  width: 1.125rem;
  height: 1.125rem;
  border-radius: 50%;
}
.setup-skeleton-dot::after {
  background: linear-gradient(100deg, transparent 0%, var(--skeleton-sheen) 50%, transparent 100%);
  animation: setup-skeleton-dot-sweep var(--motion-progress-duration) linear var(--skeleton-delay, 0ms) infinite;
}
.setup-skeleton-bar {
  width: var(--skeleton-width, 60%);
  height: .625rem;
  border-radius: 999px;
}
.setup-skeleton-bar::after {
  background: linear-gradient(100deg, transparent 12%, var(--skeleton-sheen) 50%, transparent 88%);
  animation: setup-skeleton-bar-sweep var(--motion-progress-duration) linear var(--skeleton-delay, 0ms) infinite;
}
.setup-recent-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--font-meta);
  color: var(--text-primary);
}
:global(:root[data-ui-active="false"]) .setup-recent {
  animation: none;
}
:global(:root[data-ui-active="false"]) .setup-recent-loading {
  animation: setup-recent-enter 0ms linear 150ms forwards;
}
:global(:root[data-ui-active="false"]) .setup-skeleton-dot::after,
:global(:root[data-ui-active="false"]) .setup-skeleton-bar::after {
  animation: none;
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .setup-recent {
    animation: none;
  }
  .setup-recent-loading {
    animation: setup-recent-enter 0ms linear 150ms forwards;
  }
  .setup-skeleton-dot::after,
  .setup-skeleton-bar::after {
    animation: none;
    opacity: 0;
  }
}
</style>
