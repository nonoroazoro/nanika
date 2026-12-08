<script lang="ts">
import { localization } from "../../localization/state.svelte";
import { operationErrorText } from "../../localization/operation-errors";
import type { RootPresentation } from "../../types/RootPresentation";
import { matchActionShortcut } from "../../logic/action-shortcuts";
import { isCompositionKey } from "../../ui/keyboard";
import SearchIcon from "../icons/SearchIcon.svelte";
import EmptyState from "../ui/EmptyState.svelte";
import type { ReadResultsRequest } from "../../types/ReadResultsRequest";
import { uiActivity } from "../../ui/activity";
import ScrollArea from "../ui/ScrollArea.svelte";
import Input from "../ui/Input.svelte";
import { onMount, tick } from "svelte";

import { RootSearchState } from "../../logic/RootSearchState.svelte";
import type { SearchResult } from "../../generated/SearchResult";
import type { TargetPlatform } from "../../generated/TargetPlatform";
import { clampIndex } from "../../logic/clampIndex";
import StatusBar from "../ui/StatusBar.svelte";
import ScanProgress from "../ui/ScanProgress.svelte";
import ResultRow from "./ResultRow.svelte";

interface Props
{
    presentations: ReadonlyMap<string, RootPresentation>;
    platform: TargetPlatform | null;
    searchState: RootSearchState;
    hasCompletedSearch: boolean;
    busy?: boolean;
    appMenuOpen: boolean;
    onAppMenu: (trigger: HTMLButtonElement) => void;
    inputError?: string | null;
    onQuery: (query: string) => void;
    onRange: (request: ReadResultsRequest) => void;
    onDismiss: () => void;
    onInvoke: (result: SearchResult, actionId: string, invocation: "default" | "explicit") => void;
    onContextMenu: (result: SearchResult, position: [number, number] | null) => Promise<void>;
}

const {
    presentations,
    platform,
    searchState,
    hasCompletedSearch,
    busy = false,
    inputError = null,
    onQuery,
    onRange,
    onDismiss,
    onInvoke,
    onContextMenu,
    appMenuOpen,
    onAppMenu
}: Props = $props();
let query = $state("");
let input = $state<HTMLInputElement>();
let list = $state<HTMLDivElement | null>(null);
let selectOnNextFocus = false;

let viewportHeight = $state(520);
let rowHeight = $state(52);
let lastRange = "";
const snapshot = $derived(searchState.snapshot);
const results = $derived(snapshot.results);
const warning = $derived(
    snapshot.warnings.map(failure =>
    {
        const text = operationErrorText(failure.error, localization.locale, value => localization.text(value));
        return failure.extensionId ? `${failure.extensionId}: ${text}` : text;
    }).join("\n\n")
);
const activeIndex = $derived(searchState.selectedIndex);
const activeResult = $derived(searchState.selectedResult);
const activeId = $derived(activeResult ? `result-${activeIndex + 1}` : undefined);
const overscan = 6;
const start = $derived(Math.max(0, Math.floor(searchState.scrollTop / rowHeight) - overscan));
const count = $derived(Math.ceil(viewportHeight / rowHeight) + overscan * 2);

// Keep the native viewport synchronized with the displayed result window.
// Only a completed new query resets the model's scroll position.
$effect.pre(() =>
{
    if (list && list.scrollTop !== searchState.scrollTop)
    {
        list.scrollTop = searchState.scrollTop;
    }
});

// ResizeObserver owns viewport synchronization; ranking and rows remain host-owned.
$effect(() =>
{
    if (!list)
    {
        return;
    }
    const element = list;
    const observer = new ResizeObserver(() =>
    {
        if (element.clientHeight > 0)
        {
            viewportHeight = element.clientHeight;
            const measured = element.querySelector("[role=option]")?.getBoundingClientRect().height;
            if (measured && measured > 0)
            {
                rowHeight = measured;
            }
        }
    });
    observer.observe(element);
    return () => observer.disconnect();
});

$effect(() =>
{
    if (!$uiActivity.visible || busy || snapshot.totalResults === 0)
    {
        return;
    }
    const key = `${snapshot.requestId}:${snapshot.resultRevision}:${start}:${count}`;
    if (key !== lastRange)
    {
        lastRange = key;
        onRange({
            sessionId: snapshot.sessionId,
            requestId: snapshot.requestId,
            resultRevision: snapshot.resultRevision,
            offset: start,
            count
        });
    }
});

onMount(() =>
{
    query = snapshot.query;
    void tick().then(() => focusQuery(true));
});

function focusQuery(selectAll = false): void
{
    input?.focus({ preventScroll: true });
    if (selectAll)
    {
        input?.select();
    }
}

function handleWindowFocus(): void
{
    const selectAll = selectOnNextFocus;
    selectOnNextFocus = false;
    focusQuery(selectAll);
}

function invoke(result: SearchResult): void
{
    const invocation = searchState.activate(result);
    if (invocation === null)
    {
        return;
    }
    selectOnNextFocus = true;
    onInvoke(result, result.actionId, "default");
}

function handleKeydown(event: KeyboardEvent): void
{
    if (!appMenuOpen && !busy && activeResult)
    {
        const action = matchActionShortcut(event, activeResult.actions, platform);
        if (action)
        {
            event.preventDefault();
            selectOnNextFocus = true;
            onInvoke(activeResult, action.id, "explicit");
            return;
        }
    }
    if (
        isCompositionKey(event)
        || (["Enter", "ArrowUp", "ArrowDown"].includes(event.key)
            && (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey))
    )
    {
        return;
    }
    if (appMenuOpen)
    {
        return;
    }
    if (event.key === "ArrowDown")
    {
        event.preventDefault();
        moveSelection(1);
        return;
    }
    if (event.key === "ArrowUp")
    {
        event.preventDefault();
        moveSelection(-1);
        return;
    }
    if (event.key === "Enter" && activeResult && !busy)
    {
        event.preventDefault();
        if (!event.repeat)
        {
            invoke(activeResult);
        }
        return;
    }
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey)
    {
        event.preventDefault();
        if (!event.shiftKey && activeResult?.entryType === "view" && !busy)
        {
            invoke(activeResult);
        }
        return;
    }
    if (event.key === "Escape")
    {
        event.preventDefault();
        onDismiss();
    }
}

function handleWindowKeydown(event: KeyboardEvent): void
{
    if (event.defaultPrevented || isCompositionKey(event))
    {
        return;
    }
    if (event.key === "Escape")
    {
        event.preventDefault();
        onDismiss();
        return;
    }
}

function moveSelection(delta: number): void
{
    const next = clampIndex(activeIndex + delta, snapshot.totalResults);
    searchState.select(next);
    if (list)
    {
        const top = next * rowHeight;
        if (top < list.scrollTop)
        {
            list.scrollTop = top;
        }
        else if (top + rowHeight > list.scrollTop + list.clientHeight)
        {
            list.scrollTop = top + rowHeight - list.clientHeight;
        }
        searchState.scrollTop = list.scrollTop;
    }
}

function _openContextMenu(result: SearchResult, event: MouseEvent): void
{
    event.preventDefault();
    if (busy)
    {
        return;
    }
    searchState.select(snapshot.resultOffset + results.indexOf(result));
    void onContextMenu(result, [event.clientX, event.clientY]);
}

function _handleVisibilityChange(): void
{
    // WebKit can restore a focused hidden window without another window focus event.
    if (document.visibilityState === "visible" && document.hasFocus())
    {
        handleWindowFocus();
    }
}
</script>

<svelte:window onfocus={handleWindowFocus} onkeydown={handleWindowKeydown} />
<svelte:document onvisibilitychange={_handleVisibilityChange} />

<main class="launcher" aria-label={localization.text({ message: "launcher-label" })}>
    <div class="collection-header">
        <span class="search-icon"><SearchIcon size={16} /></span>
        <Input
            variant="search"
            bind:ref={input}
            bind:value={query}
            role="combobox"
            aria-label={localization.text({ message: "launcher-search" })}
            aria-autocomplete="list"
            aria-invalid={inputError !== null}
            aria-describedby={inputError ? "query-error" : undefined}
            aria-controls="root-results"
            aria-expanded={results.length > 0}
            aria-activedescendant={activeId}
            autocomplete="off"
            spellcheck="false"
            placeholder={localization.text({ message: "launcher-search" })}
            oninput={(event =>
            {
                selectOnNextFocus = false;
                onQuery(event.currentTarget.value);
            })}
            onkeydown={handleKeydown}
        />
        <ScanProgress
            delay={200}
            label={snapshot.pendingExtensions.length > 0
            ? localization.text({
                message: "launcher-searching-count",
                args: { count: snapshot.pendingExtensions.length }
            })
            : null}
        />
    </div>

    <!-- Keep keyboard navigation and typing in the combobox across the whole results surface. -->
    <section
        class="results"
        aria-label={localization.text({ message: "launcher-results" })}
        aria-busy={busy && !inputError}
        onmousedowncapture={event =>
        {
            if (event.target instanceof Element && event.target.closest(".warning"))
            {
                return;
            }
            event.preventDefault();
            focusQuery();
        }}
    >
        {#if inputError}
            <div id="query-error" class="warning error" role="alert">{inputError}</div>
        {/if}
        {#if warning}
            <div class="warning" role="status">
                {warning}
            </div>
        {/if}
        {#if results.length > 0}
            <ScrollArea
                bind:viewport={list}
                viewportClass="root-viewport"
                onscroll={() =>
                {
                    searchState.scrollTop = list?.scrollTop ?? 0;
                }}
            >
                <ul
                    id="root-results"
                    role="listbox"
                >
                    <li role="presentation" aria-hidden="true" style:height={`${snapshot.resultOffset * rowHeight}px`}>
                    </li>
                    {#each results as result, index (RootSearchState.identity(result))}
                        <ResultRow
                            query={snapshot.query}
                            presentation={presentations.get(result.extensionId)!.presentation}
                            {platform}
                            {result}
                            position={snapshot.resultOffset + index + 1}
                            total={snapshot.totalResults}
                            onContextMenu={event =>
                            {
                                void _openContextMenu(result, event);
                            }}
                            active={activeResult !== null && snapshot.resultOffset + index === activeIndex}
                            onInvoke={() =>
                            {
                                if (!busy)
                                {
                                    invoke(result);
                                }
                            }}
                        />
                    {/each}
                    <li
                        role="presentation"
                        aria-hidden="true"
                        style:height={`${Math.max(0, snapshot.totalResults - snapshot.resultOffset - results.length) * rowHeight}px`}
                    >
                    </li>
                </ul>
            </ScrollArea>
        {:else if snapshot.pendingExtensions.length > 0}
            <div class="empty" role="status"><span>{localization.text({ message: "launcher-searching" })}</span></div>
        {:else if hasCompletedSearch}
            <div class="empty">
                <EmptyState
                    title={localization.text({ message: "launcher-empty" })}
                    description={localization.text({ message: "search-empty-description" })}
                >
                    {#snippet icon()}<SearchIcon size={48} strokeWidth={1.5} />{/snippet}
                </EmptyState>
            </div>
        {/if}
    </section>
    <StatusBar
        trailingText={snapshot.pendingExtensions.length
        ? localization.text({
            message: "launcher-searching-count",
            args: { count: snapshot.pendingExtensions.length }
        })
        : null}
        leadingEntries={[{
            id: "app-menu",
            title: localization.text({ message: "launcher-menu" }),
            icon: "app",
            iconOnly: true,
            menu: { controls: "context-menu", expanded: appMenuOpen }
        }]}
        onInvoke={(id, trigger) =>
        {
            if (id === "app-menu")
            {
                onAppMenu(trigger);
            }
        }}
    />
</main>

<style>
.launcher {
  position: relative;
  display: grid;
  grid-template-rows: var(--search-height) minmax(0, 1fr) auto;
  width: 100%;
  height: 100%;
  overflow: hidden;
  border: 0;
  border-radius: var(--radius-window);
  background: var(--surface-window);
}

.search-icon { display: grid; place-items: center; color: var(--text-tertiary); }

.results {
  position: relative;
  display: flex;
  flex-direction: column;
  min-height: 0;
  padding: var(--space-2) 0 var(--space-2) var(--space-2);
}

:global(.root-viewport) { overflow-anchor: none; }

ul {
  flex: 1;
  min-height: 0;
  margin: 0;
  padding: 0;
  list-style: none;
}

.empty {
  flex: 1;
  display: grid;
  height: 100%;
  place-content: center;
  gap: var(--space-1);
  padding-inline-end: var(--space-2);
  color: var(--text-secondary);
  text-align: center;
}

.warning {
  max-height: 25vh;
  flex-shrink: 0;
  margin-inline-end: var(--space-2);
  overflow: auto;
  overflow-anchor: none;
  overflow-wrap: anywhere;
  overscroll-behavior: contain;
  padding: var(--space-2) var(--space-3);
  color: var(--text-secondary);
  font-size: var(--font-meta);
  white-space: pre-wrap;
  -webkit-user-select: text;
  user-select: text;
}

.warning.error {
  color: var(--text-danger);
}
</style>
