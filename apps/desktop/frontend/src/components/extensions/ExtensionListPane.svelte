<script lang="ts">
import { localization } from "../../localization/state.svelte";
import FolderOpenIcon from "../icons/FolderOpenIcon.svelte";
import SearchIcon from "../icons/SearchIcon.svelte";
import Button from "../ui/Button.svelte";
import EmptyState from "../ui/EmptyState.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import CachedFileIcon from "./CachedFileIcon.svelte";
import ExtensionIcon from "./ExtensionIcon.svelte";
import SemanticContentIcon from "./SemanticContentIcon.svelte";

import type { ExtensionListState } from "./ExtensionListState.svelte";
import type { ListItem } from "../../generated/ListItem";
import type { ListView } from "../../generated/ListView";
import type { TextPresentation } from "../../localization/TextPresentation";

let {
    list,
    routeId,
    extensionId,
    presentation,
    resourceOrigin,
    canLoadMore,
    state: listState,
    container = $bindable(),
    viewport = $bindable(),
    rowMeasure = $bindable(),
    headingMeasure = $bindable(),
    onFocusSearch,
    onSelectItem,
    onActivateItem,
    onContextMenu,
    onConfigure
}: {
    list: ListView;
    routeId: number;
    extensionId: string;
    presentation: TextPresentation;
    resourceOrigin: string;
    canLoadMore: boolean;
    state: ExtensionListState;
    container?: HTMLDivElement;
    viewport?: HTMLDivElement | null;
    rowMeasure?: HTMLDivElement;
    headingMeasure?: HTMLDivElement;
    onFocusSearch: () => void;
    onSelectItem: (id: string) => void;
    onActivateItem: (item: ListItem) => void;
    onContextMenu: (itemId: string | null, event: MouseEvent) => void;
    onConfigure: () => Promise<void>;
} = $props();
</script>

<!-- The combobox owns list navigation, including clicks on empty space. -->
<div
    class="list-pane"
    bind:this={container}
    onmousedowncapture={event =>
    {
        if (event.target instanceof Element && event.target.closest("button"))
        {
            return;
        }
        event.preventDefault();
        onFocusSearch();
    }}
>
    <div class="row-measure" bind:this={rowMeasure} aria-hidden="true"></div>
    <div class="heading-measure" bind:this={headingMeasure} aria-hidden="true">Section</div>
    {#if listState.totalItems > 0 || list.has_more}
        <ScrollArea
            bind:viewport
            onscroll={event => listState.onNativeScroll(event.currentTarget.scrollTop)}
            viewportClass="extension-viewport"
        >
            <ul
                class="collection-track"
                style:height={`${listState.geometry.extent}px`}
                id="extension-items"
                role="listbox"
                aria-label={presentation.text(list.title, localization.locale)}
            >
                {#each list.sections as section, sectionIndex (section.id)}
                    {@const sectionStart = listState.sectionStarts[sectionIndex]!}
                    <li role="presentation">
                        {#if section.title}
                            <h2
                                class="section-heading"
                                style:transform={`translate3d(0, ${sectionStart.top - listState.coordinateShift}px, 0)`}
                            >
                                {presentation.text(section.title, localization.locale)}
                            </h2>
                        {/if}
                        <ul
                            class="section-window"
                            role="group"
                            aria-label={section.title
                            ? presentation.text(section.title, localization.locale)
                            : localization.text({ message: "view-items" })}
                            style:transform={`translate3d(0, ${
                                sectionStart.top + (section.title ? listState.headingHeight : 0)
                                + section.offset * listState.rowHeight - listState.coordinateShift
                            }px, 0)`}
                        >
                            {#each section.items as item, index (item.id)}
                                <li
                                    id={`view-item-${routeId}-${item.id}`}
                                    role="option"
                                    aria-posinset={sectionStart.index + section.offset + index + 1}
                                    aria-setsize={listState.totalItems}
                                    aria-selected={item.id === listState.selected?.id}
                                    aria-disabled={false}
                                    oncontextmenu={event => onContextMenu(item.id, event)}
                                    onclick={event =>
                                    {
                                        onFocusSearch();
                                        if (list.layout === "plain")
                                        {
                                            if (event.detail <= 1)
                                            {
                                                onActivateItem(item);
                                            }
                                        }
                                        else if (item.id !== listState.selected?.id)
                                        {
                                            onSelectItem(item.id);
                                        }
                                    }}
                                    ondblclick={() =>
                                    {
                                        if (list.layout === "split")
                                        {
                                            onActivateItem(item);
                                        }
                                    }}
                                    onkeydown={event =>
                                    {
                                        if (event.key === "Enter" || event.key === " ")
                                        {
                                            event.preventDefault();
                                            onActivateItem(item);
                                        }
                                    }}
                                >
                                    <div class="collection-row option-surface">
                                        <span class="collection-icon" aria-hidden="true">
                                            {#if item.icon}
                                                {#if typeof item.icon === "string"}
                                                    <SemanticContentIcon kind={item.icon} />
                                                {:else if "package" in item.icon}
                                                    <ExtensionIcon
                                                        src={`${resourceOrigin}/${extensionId}/package/${item.icon.package.path}`}
                                                    />
                                                {:else}
                                                    <CachedFileIcon
                                                        reference={item.icon.native}
                                                        {resourceOrigin}
                                                        {extensionId}
                                                    />
                                                {/if}
                                            {/if}
                                        </span>
                                        {#if item.subtitle}
                                            <span class="item-copy">
                                                <span class="collection-title">
                                                    {presentation.text(item.title, localization.locale)}
                                                </span>
                                                <small>{presentation.text(item.subtitle, localization.locale)}</small>
                                            </span>
                                        {:else}
                                            <span class="collection-title">
                                                {presentation.text(item.title, localization.locale)}
                                            </span>
                                        {/if}
                                    </div>
                                </li>
                            {/each}
                        </ul>
                    </li>
                {/each}
            </ul>
            {#if listState.items.length === 0}
                <span class="loading-items" role="status">{localization.text({ message: "view-loading-items" })}</span>
            {/if}
        </ScrollArea>
        {#if listState.rangeRead.failed}
            <div class="range-error" role="status">
                <span>{localization.text({ message: "view-items-load-failed" })}</span>
                <Button variant="outline" disabled={!canLoadMore} onclick={() => listState.rangeRead.reset()}>
                    {localization.text({ message: "action-retry" })}
                </Button>
            </div>
        {/if}
    {:else}
        <div class="list-empty">
            {#if !list.empty_loading}
                <EmptyState
                    title={presentation.text(list.empty_title, localization.locale)}
                    description={presentation.text(list.empty_description, localization.locale)}
                >
                    {#snippet icon()}
                        {#if list.search_text.trim()}
                            <SearchIcon size={48} strokeWidth={1.5} />
                        {:else}
                            <FolderOpenIcon size={48} strokeWidth={1.5} />
                        {/if}
                    {/snippet}
                </EmptyState>
                {#if list.empty_configuration}
                    <Button variant="outline" size="action" onclick={onConfigure}>
                        {presentation.text(list.empty_configuration.title, localization.locale)}
                    </Button>
                {/if}
            {/if}
        </div>
    {/if}
</div>

<style>
.list-pane { position: relative; display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; padding: var(--space-2) 0 var(--space-2) var(--space-2); overflow-x: hidden; }
ul { list-style: none; margin: 0; padding: 0; }
.collection-track { position: relative; flex: none; overflow: hidden; }
.section-window, .section-heading { position: absolute; top: 0; left: 0; width: 100%; }
.list-pane [role='group'] { display: grid; grid-template-columns: minmax(0, 1fr); }
.heading-measure { position: absolute; visibility: hidden; pointer-events: none; }
.row-measure { position: absolute; height: var(--row-height); width: 0; visibility: hidden; pointer-events: none; }
.list-pane :global(.extension-viewport) { overflow-anchor: none; }
.loading-items { position: absolute; inset: var(--space-5) var(--space-2) auto 0; text-align: center; color: var(--text-secondary); font-size: var(--font-meta); pointer-events: none; opacity: 0; animation: loading-reveal var(--motion-enter) var(--motion-ease) 180ms forwards; }
@keyframes loading-reveal { to { opacity: 1; } }
:global(:root[data-ui-active="false"]) .loading-items { animation: loading-reveal 0s linear 180ms forwards; }
@media (prefers-reduced-motion: reduce) {
  .loading-items { animation: loading-reveal 0s linear 180ms forwards; }
}
.range-error { position: absolute; z-index: 2; right: var(--space-2); bottom: var(--space-2); left: var(--space-2); display: flex; justify-content: space-between; align-items: center; gap: var(--space-2); padding: var(--space-2) var(--space-3); border: 1px solid var(--border-danger); border-radius: var(--control-radius); background: var(--surface-popup); box-shadow: var(--shadow-popup); color: var(--text-primary); font-size: var(--font-meta); }
h2, .heading-measure { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--font-meta); font-weight: 500; color: var(--text-secondary); padding: var(--space-2) var(--space-3); margin: 0; }
[role='option'] { min-width: 0; }
.option-surface { grid-template-columns: var(--icon-size) minmax(0, 1fr); }
@media (hover: hover) and (pointer: fine) {
  [role='option']:hover:not([aria-disabled='true']) > .option-surface { background-color: var(--surface-hovered); }
}
[role='option'][aria-selected='true'] > .option-surface, [role='option'][aria-selected='true']:hover > .option-surface { background-color: var(--surface-selected); }
.item-copy { display: flex; min-width: 0; flex: 1; flex-direction: column; justify-content: center; line-height: 1.25; }
.item-copy > span, .item-copy > small { display: block; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
small { color: var(--text-secondary); font-size: var(--font-meta); margin-top: var(--space-1); }
.list-empty { display: flex; flex: 1; min-width: 0; flex-direction: column; align-items: center; justify-content: center; gap: var(--space-3); padding-inline-end: var(--space-2); }
</style>
