<script lang="ts">
import { onDestroy, onMount, untrack } from "svelte";

import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import { localization } from "../../localization/state.svelte";
import { confirmActionInvocation } from "../../ui/action-confirmation";
import { uiActivity } from "../../ui/activity";
import { isCompositionKey } from "../../ui/keyboard";
import { styleMotion } from "../motion/style";
import BackButton from "../ui/BackButton.svelte";
import Input from "../ui/Input.svelte";
import ScanProgress from "../ui/ScanProgress.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import SegmentedControl from "../ui/SegmentedControl.svelte";
import Select from "../ui/Select.svelte";
import StatusBar from "../ui/StatusBar.svelte";
import ExtensionListPane from "./ExtensionListPane.svelte";
import { ExtensionListState } from "./ExtensionListState.svelte";
import ViewDetail from "./ViewDetail.svelte";

import type { ExtensionViewSnapshot } from "../../generated/ExtensionViewSnapshot";
import type { ListItem } from "../../generated/ListItem";
import type { OperationError } from "../../generated/OperationError";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextDocument } from "../../generated/TextDocument";
import type { TextRead } from "../../generated/TextRead";
import type { TextPresentation } from "../../localization/TextPresentation";
import type { ViewInteraction } from "../../types/ViewInteraction";

const {
    textScope,
    onReadText,
    snapshot,
    extensionName,
    presentation,
    query,
    resourceOrigin,
    busy,
    canLoadMore,
    error,
    onQuery,
    onEvent,
    onResume,
    onBack,
    onContextMenu,
    menuOpen,
    onMenu,
    onConfigure
}: {
    textScope: string;
    onReadText: (read: TextRead) => Promise<TextChunk>;
    snapshot: ExtensionViewSnapshot;
    extensionName: string;
    presentation: TextPresentation;
    query: string;
    resourceOrigin: string;
    busy: boolean;
    canLoadMore: boolean;
    error: string | null;
    onQuery: (text: string, minimumItems: number) => void;
    onEvent: (event: ViewInteraction) => Promise<number | null>;
    onResume: () => void;
    onBack: () => void;
    menuOpen: boolean;
    onMenu: (trigger: HTMLButtonElement) => void;
    onConfigure: () => Promise<void>;
    onContextMenu: (itemId: string | null, position: [number, number] | null) => Promise<void>;
} = $props();

let input = $state<HTMLInputElement>();
let listPane = $state<HTMLDivElement | null>(null);
let detailPane = $state<HTMLDivElement | null>(null);
let listContainer = $state<HTMLDivElement>();
let rowMeasure = $state<HTMLDivElement>();
let headingMeasure = $state<HTMLDivElement>();

const listState = new ExtensionListState({
    canLoadMore: () => canLoadMore,
    detailPane: () => detailPane,
    listContainer: () => listContainer,
    listPane: () => listPane,
    onEvent: async event => onEvent(event),
    presentation: () => presentation,
    rowMeasure: () => rowMeasure,
    snapshot: () => snapshot,
    visible: () => $uiActivity.visible
});

const list = $derived(listState.list);
const detail = $derived(listState.detail);
const detailPresentation = $derived(listState.detailPresentation);
const detailTitle = $derived(detail?.title ? detailPresentation.text(detail.title, localization.locale) : null);
const actions = $derived(list ? listState.selected?.actions ?? [] : detail?.actions ?? []);
const primaryAction = $derived(
    actions.find(action =>
        action.style === "primary" && action.enabled && action.allow_default_execution && !action.confirmation_title
    ) ?? null
);
const secondaryActions = $derived(actions.filter(action => action.style !== "primary"));

let alive = true;
let confirming = $state(false);
let confirmationError = $state.raw<OperationError | null>(null);
const confirmationErrorText = $derived(
    confirmationError
        ? operationErrorText(confirmationError, localization.locale, value => localization.text(value))
        : null
);
onDestroy(() =>
{
    alive = false;
});

const leadingStatusEntries = $derived(secondaryActions.map(action => ({
    id: `action:${action.id}`,
    title: listState.actionPresentation.text(action.title, localization.locale),
    destructive: action.style === "destructive",
    disabled: confirming || !action.enabled
})));
let detectedLanguage = $state<{ document: TextDocument; label: string | null; } | null>(null);
// Follow the displayed preview, which remains visible while a selection is pending.
const languageLabel = $derived(
    detail?.content.kind === "text" && detail.content.syntax_highlighting
        && detectedLanguage?.document.id === detail.content.document.id
        && detectedLanguage.document.revision === detail.content.document.revision
        ? detectedLanguage.label
        : null
);
const trailingStatusEntries = $derived(
    primaryAction
        ? [{
            id: `action:${primaryAction.id}`,
            title: listState.actionPresentation.text(primaryAction.title, localization.locale),
            disabled: !primaryAction.enabled,
            keys: ["↵"],
            ariaShortcut: "Enter"
        }]
        : []
);
const errorMotion = styleMotion({
    properties: ["opacity", "transform"],
    enterFrom: { opacity: "0", transform: "translateY(-4px)" },
    duration: "--motion-enter"
});

$effect(() =>
{
    listState.syncSettledPreview();
});

$effect(() =>
{
    const pane = listPane;
    if (!pane || listState.logicalHeight <= listState.geometry.extent)
    {
        return;
    }
    // Only thumb/track navigation uses the compressed range. Wheel deltas already
    // describe content displacement and must not acquire the track's scale factor.
    const onWheel = (event: WheelEvent): void => listState.handleWheel(event);
    pane.addEventListener("wheel", onWheel, { passive: false });
    return () => pane.removeEventListener("wheel", onWheel);
});

$effect(() =>
{
    const pane = listPane;
    const measure = rowMeasure;
    const heading = headingMeasure;
    if (!pane || !measure || !heading)
    {
        return;
    }
    const observer = new ResizeObserver(() =>
    {
        listState.viewportHeight = pane.clientHeight;
        listState.rowHeight = measure.getBoundingClientRect().height;
        listState.headingHeight = heading.getBoundingClientRect().height;
    });
    observer.observe(pane);
    observer.observe(measure);
    observer.observe(heading);
    return () => observer.disconnect();
});

$effect(() =>
{
    listState.syncScope();
});

$effect(() =>
{
    listState.loadVisibleRange();
});

$effect(() =>
{
    listState.reconcileRevision();
});

$effect(() =>
{
    const current = list;
    const routeId = snapshot.routeId;
    untrack(() => listState.syncCollectionScroll(current, routeId));
});

$effect(() =>
{
    listState.syncDetailScroll();
});

onMount(() =>
{
    focusSearch();
    onResume();
});

function handleFocus(): void
{
    focusSearch();
    onResume();
}

function focusSearch(): void
{
    if (input)
    {
        input.focus({ preventScroll: true });
    }
    else if (document.activeElement instanceof HTMLElement)
    {
        document.activeElement.blur();
    }
}

function activateItem(item: ListItem): void
{
    const primary = item.actions.find(action =>
        action.style === "primary" && action.enabled && action.allow_default_execution && !action.confirmation_title
    );
    if (primary)
    {
        void onEvent({ kind: "actionInvoked", item_id: item.id, action_id: primary.id, invocation: "default" });
    }
}

async function invokeAction(actionId: string): Promise<void>
{
    if (confirming)
    {
        return;
    }
    const action = actions.find(candidate => candidate.id === actionId);
    if (!action || !action.enabled)
    {
        return;
    }
    const current = snapshot;
    const itemId = listState.selected?.id ?? null;
    confirming = Boolean(action.confirmation_title);
    confirmationError = null;
    try
    {
        const decision = action.confirmation_title
            ? await confirmActionInvocation({
                action,
                confirmationTitle: action.confirmation_title,
                presentation: listState.actionPresentation,
                locale: () => localization.locale,
                icon: action.icon
                    ? { kind: "symbol", name: action.icon }
                    : { kind: "image", url: snapshot.extensionIconUrl },
                authorize: () =>
                    alive && snapshot.routeId === current.routeId && snapshot.instanceId === current.instanceId
                    && snapshot.revision === current.revision && itemId === (listState.selected?.id ?? null)
            })
            : null;
        const invocation = action.confirmation_title ? decision?.invocation ?? null : "explicit";
        if (!invocation)
        {
            return;
        }
        await onEvent({
            kind: "actionInvoked",
            item_id: itemId,
            action_id: action.id,
            invocation
        });
    }
    catch (failure)
    {
        confirmationError = operationFailure(failure, "viewOperationFailed");
    }
    finally
    {
        confirming = false;
    }
}

function handleKeydown(event: KeyboardEvent): void
{
    if (event.defaultPrevented || isCompositionKey(event))
    {
        return;
    }
    if (event.target instanceof HTMLSelectElement)
    {
        return;
    }
    if (event.key === "Escape")
    {
        event.preventDefault();
        onBack();
        return;
    }
    const verticalNavigation = (event.key === "ArrowDown" || event.key === "ArrowUp")
        && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey;
    const fromDetail = list === null && event.target === document.body;
    if (event.target !== input && !fromDetail)
    {
        return;
    }
    if (verticalNavigation)
    {
        event.preventDefault();
        if (!list || !listState.totalItems)
        {
            return;
        }
        focusSearch();
        listState.moveSelection(event.key === "ArrowDown" ? 1 : -1);
    }
    if (
        event.key === "Enter" && !listState.hasPendingKeyboard
        && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey
    )
    {
        const action = primaryAction;
        if (action)
        {
            event.preventDefault();
            if (event.repeat)
            {
                return;
            }
            void onEvent({
                kind: "actionInvoked",
                item_id: listState.selected?.id ?? null,
                action_id: action.id,
                invocation: "default"
            });
        }
    }
}

function _openContextMenu(itemId: string | null, event: MouseEvent): void
{
    event.preventDefault();
    if (list && !itemId)
    {
        return;
    }
    void onContextMenu(itemId, [event.clientX, event.clientY]);
}
</script>

<svelte:window
    onkeydown={handleKeydown}
    onfocus={handleFocus}
/>

<main
    class="extension-view"
    aria-label={list ? presentation.text(list.title, localization.locale) : detailTitle ?? localization.text({ message: "view-label" })}
    oncontextmenu={list ? undefined : event => _openContextMenu(null, event)}
>
    <header class={["collection-header", { "has-filter": Boolean(list?.filter) }]}>
        <BackButton onclick={onBack} />
        {#if list}
            <Input
                variant="search"
                bind:ref={input}
                value={query}
                role="combobox"
                aria-label={presentation.text(list.search_placeholder, localization.locale) || localization.text({ message: "view-search" })}
                placeholder={presentation.text(list.search_placeholder, localization.locale)}
                aria-autocomplete="list"
                aria-controls="extension-items"
                aria-expanded={listState.totalItems > 0}
                aria-activedescendant={listState.selected && listState.items.some(item => item.id === listState.selected?.id)
                ? `view-item-${snapshot.routeId}-${listState.selected.id}`
                : undefined}
                autocomplete="off"
                spellcheck="false"
                oninput={event =>
                {
                    onQuery(event.currentTarget.value, listState.initialItemCount());
                }}
            />
            {#if list.filter}
                {#if list.filter.options.length <= 5}
                    <SegmentedControl
                        class="filter"
                        compact
                        preserveFocus
                        value={list.filter.selected_value}
                        label={localization.text({ message: "view-content-filter" })}
                        options={list.filter.options.map(option => ({
                            value: option.value,
                            label: presentation.text(option.title, localization.locale)
                        }))}
                        onChange={value =>
                        {
                            if (list.filter && value !== list.filter.selected_value)
                            {
                                void onEvent({
                                    kind: "filterChanged",
                                    filter_id: list.filter.id,
                                    value,
                                    minimum_items: listState.initialItemCount()
                                });
                            }
                        }}
                    />
                {:else}
                    <div class="filter">
                        <Select
                            value={list.filter.selected_value}
                            label={localization.text({ message: "view-content-filter" })}
                            options={list.filter.options.map(option => ({
                                value: option.value,
                                label: presentation.text(option.title, localization.locale)
                            }))}
                            onChange={value =>
                            {
                                if (list.filter && value !== list.filter.selected_value)
                                {
                                    void onEvent({
                                        kind: "filterChanged",
                                        filter_id: list.filter.id,
                                        value,
                                        minimum_items: listState.initialItemCount()
                                    });
                                }
                            }}
                        />
                    </div>
                {/if}
            {/if}
        {:else}
            <h1>{detailTitle ?? localization.text({ message: "view-details" })}</h1>
        {/if}
        <ScanProgress
            label={list?.empty_loading ? presentation.text(list.empty_loading, localization.locale) : null}
            delay={200}
        />
    </header>
    {#if error || confirmationErrorText}
        <div class="error" role="alert" {@attach errorMotion}>
            {error ?? confirmationErrorText}
        </div>
    {/if}
    <div class={["content", { split: listState.showSplit }]} aria-busy={busy}>
        {#if list}
            <ExtensionListPane
                {list}
                routeId={snapshot.routeId}
                extensionId={snapshot.extensionId}
                {presentation}
                {resourceOrigin}
                {canLoadMore}
                state={listState}
                bind:container={listContainer}
                bind:viewport={listPane}
                bind:rowMeasure
                bind:headingMeasure
                onFocusSearch={focusSearch}
                onSelectItem={id => listState.selectItem(id)}
                onActivateItem={activateItem}
                onContextMenu={(itemId, event) => _openContextMenu(itemId, event)}
                {onConfigure}
            />
        {/if}
        {#if !list || listState.showSplit}
            <div class="detail-pane" aria-busy={listState.detailPending}>
                <ScrollArea bind:viewport={detailPane}>
                    {#if detail}
                        <ViewDetail
                            {detail}
                            presentation={detailPresentation}
                            busy={!canLoadMore || listState.detailPending}
                            {onReadText}
                            onLanguageChange={(document, label) =>
                            {
                                detectedLanguage = { document, label };
                            }}
                            {textScope}
                            viewport={detailPane}
                            revision={snapshot.revision}
                            {resourceOrigin}
                            extensionId={snapshot.extensionId}
                        />
                    {/if}
                </ScrollArea>
            </div>
        {/if}
    </div>
    <StatusBar
        leadingEntries={[{
            id: "extension-menu",
            title: localization.text({ message: "extension-menu-label", args: { name: extensionName } }),
            icon: { src: snapshot.extensionIconUrl },
            iconOnly: true,
            menu: { controls: "context-menu", expanded: menuOpen }
        }, ...leadingStatusEntries]}
        trailingEntries={trailingStatusEntries}
        trailingText={languageLabel}
        onInvoke={(id, trigger) =>
        {
            if (id === "extension-menu")
            {
                onMenu(trigger);
            }
            else
            {
                void invokeAction(id.slice("action:".length));
            }
        }}
    />
</main>

<style>
.extension-view { display: flex; flex-direction: column; width: 100%; height: 100%; overflow: hidden; border: 0; border-radius: var(--radius-window); background: var(--surface-window); color: var(--text-primary); }
header { position: relative; }
header.has-filter { grid-template-columns: var(--icon-size) minmax(0, 1fr) fit-content(50%); }
h1 { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--font-search); line-height: 1.2; }
/* Pending requests retain toolbar contrast; aria-busy communicates activity without gating input. */
header :global(button:disabled) { opacity: 1; }
.content { display: flex; flex: 1; min-height: 0; }
.content :global(.list-pane), .detail-pane { display: flex; min-width: 0; min-height: 0; flex: 1; overflow: hidden; }
.split :global(.list-pane) { flex: 0 1 38%; }
.split .detail-pane { flex: 1 1 62%; border-inline-start: 1px solid var(--border-subtle); }
.error { margin: var(--space-2) var(--space-4) 0; padding: var(--space-2) var(--space-3); border: 1px solid var(--border-danger); border-radius: var(--control-radius); background: var(--surface-popup); color: var(--text-danger); font-size: var(--font-meta); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 35%; overflow: auto; flex-shrink: 0; -webkit-user-select: text; user-select: text; }
</style>
