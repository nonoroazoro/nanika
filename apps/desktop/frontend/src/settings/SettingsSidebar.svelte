<script lang="ts">
import MorphIcon from "../components/icons/MorphIcon.svelte";
import { operationErrorText } from "../localization/operation-errors";
import { localization } from "../localization/state.svelte";
import { isCompositionKey } from "../ui/keyboard";
import { Tooltip } from "bits-ui";
import TruncatedButton from "../components/ui/TruncatedButton.svelte";
import Button from "../components/ui/Button.svelte";
import EmptyState from "../components/ui/EmptyState.svelte";
import DismissButton from "../components/ui/DismissButton.svelte";
import SearchIcon from "../components/icons/SearchIcon.svelte";
import InfoIcon from "../components/icons/InfoIcon.svelte";
import Input from "../components/ui/Input.svelte";
import ShortcutKeys from "../components/ui/ShortcutKeys.svelte";
import { styleMotion } from "../components/motion/style";
import ScrollArea from "../components/ui/ScrollArea.svelte";
import SelectionHighlight from "../components/motion/SelectionHighlight.svelte";
import ExtensionIcon from "../components/extensions/ExtensionIcon.svelte";
import type { ExtensionSettings } from "../generated/ExtensionSettings";
import type { LocalizedText } from "../generated/LocalizedText";
import type { ExtensionResourceScope } from "../generated/ExtensionResourceScope";
import type { SettingsSearchEntry } from "../generated/SettingsSearchEntry";
import type { SettingsSearchTarget } from "../generated/SettingsSearchTarget";
import type { SettingsSearchState } from "./SettingsSearchState.svelte";
import { settingsAnchor } from "./anchor";
import { groupSearchResults } from "./groupSearchResults";

let { extensions, selection, revealed, search, input = $bindable(), searchShortcut, onNavigate, onQuery, text, ready }:
    {
        extensions: ExtensionSettings[];
        ready: boolean;
        text: (value: LocalizedText, scope?: ExtensionResourceScope) => string;
        selection: string;
        revealed: string | null;
        search: SettingsSearchState;
        input?: HTMLInputElement;
        searchShortcut: string;
        onNavigate: (page: string, target: SettingsSearchTarget) => void;
        onQuery: (query: string) => void;
    } = $props();
const shortcutMotion = styleMotion({ properties: ["opacity"], scope: ".search-field" });
const clearMotion = styleMotion({
    properties: ["opacity", "transform"],
    enterFrom: { opacity: "0", transform: "scale(0.92)" },
    duration: "--motion-control"
});
let composing = false;
let navigation = $state<HTMLElement | null>(null);
let selectedButton = $state<HTMLElement | null>(null);
// Keep navigation until the first completed search, just as later queries retain their results.
const showingResults = $derived(
    ready && search.query.trim().length > 0 && (search.hasCompletedSearch || search.error !== null)
);
const groups = $derived(groupSearchResults(search.results));

// Resolve the selected DOM destination after the keyed navigation has been rendered.
$effect(() =>
{
    const selectable = showingResults
        ? revealed !== null && groups.some(group => group.pageId === selection)
        : selection === "general" || selection === "about" || extensions.some(extension => extension.id === selection);
    selectedButton = selectable ? navigation?.querySelector<HTMLElement>("button.active") ?? null : null;
});

function _resultSelected(entry: SettingsSearchEntry): boolean
{
    return entry.pageId === selection && settingsAnchor(entry.pageId, entry.target) === revealed;
}

function _entryTitleCounts(entries: SettingsSearchEntry[]): Map<string, number>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const counts = new Map<string, number>();
    for (const entry of entries)
    {
        const label = text(entry.title, entry.titleResourceScope);
        counts.set(label, (counts.get(label) ?? 0) + 1);
    }
    return counts;
}
</script>

<div class="search-field" data-state={search.query ? "filled" : "empty"}>
    <SearchIcon size={16} strokeWidth={1.75} />
    <Input
        bind:ref={input}
        variant="embedded"
        value={search.query}
        aria-label={localization.text({ message: "settings-search" })}
        aria-keyshortcuts={searchShortcut}
        placeholder={localization.text({ message: "settings-search-placeholder" })}
        autocomplete="off"
        spellcheck={false}
        oninput={event =>
        {
            if (!composing)
            {
                onQuery(event.currentTarget.value);
            }
        }}
        oncompositionstart={() =>
        {
            composing = true;
        }}
        oncompositionend={event =>
        {
            composing = false;
            onQuery(event.currentTarget.value);
        }}
        onkeydown={event =>
        {
            if (!isCompositionKey(event) && event.key === "ArrowDown")
            {
                event.preventDefault();
                navigation?.querySelector<HTMLButtonElement>("button")?.focus();
            }
        }}
    />
    <span class="search-accessory">
        <span class="search-shortcut" {@attach shortcutMotion}>
            <ShortcutKeys keys={searchShortcut === "Meta+F" ? ["⌘", "F"] : ["Ctrl", "F"]} />
        </span>
        {#if search.query}
            <span class="search-clear" {@attach clearMotion}>
                <DismissButton
                    label={localization.text({ message: "settings-search-clear" })}
                    onmousedown={event => event.preventDefault()}
                    onclick={() =>
                    {
                        onQuery("");
                        input?.focus({ preventScroll: true });
                    }}
                />
            </span>
        {/if}
    </span>
</div>
<Tooltip.Provider>
    <ScrollArea>
        <nav
            bind:this={navigation}
            aria-label={localization.text({ message: showingResults ? "settings-search-results" : "settings-sections" })}
            aria-busy={search.busy}
        >
            {#if showingResults}
                {#if search.error}
                    <p class="search-message" role="alert">
                        {operationErrorText(search.error, localization.locale, value => localization.text(value))}
                    </p>
                    <Button onclick={() => search.refresh()}>{localization.text({ message: "action-retry" })}</Button>
                {:else if search.results.length === 0}
                    <EmptyState
                        title={localization.text({ message: "settings-search-empty" })}
                        description={localization.text({ message: "search-empty-description" })}
                    >
                        {#snippet icon()}<SearchIcon size={48} strokeWidth={1.5} />{/snippet}
                    </EmptyState>
                {:else}
                    <span class="sr-only" role="status">{
                        localization.text({ message: "settings-search-count", args: { count: search.results.length } })
                    }</span>
                    {#each groups as group (group.pageId)}
                        {const titleCounts = $derived(_entryTitleCounts(group.entries))}
                        {const pageLabel = $derived(text(group.title, group.resourceScope))}
                        <section class="result-group" aria-label={pageLabel}>
                            <h2>
                                <TruncatedButton
                                    pressFeedback={false}
                                    label={pageLabel}
                                    class={{ active: revealed === settingsAnchor(group.pageId, { kind: "page" }) }}
                                    aria-disabled={search.busy || undefined}
                                    onclick={() =>
                                    {
                                        if (!search.busy)
                                        {
                                            onNavigate(group.pageId, { kind: "page" });
                                        }
                                    }}
                                >
                                    {#snippet icon()}{@render pageIcon(group.pageId)}{/snippet}
                                </TruncatedButton>
                            </h2>
                            {#each group.entries as entry (settingsAnchor(entry.pageId, entry.target))}
                                {const fieldLabel = $derived(text(entry.title, entry.titleResourceScope))}
                                {
                                    const groupLabel = $derived(
                                        entry.groupTitle
                                            ? text(
                                                entry.groupTitle,
                                                entry.target.kind === "command"
                                                    ? undefined
                                                    : (entry.pageResourceScope ?? entry.titleResourceScope)
                                            )
                                            : null
                                    )
                                }
                                {
                                    const entryLabel = $derived(
                                        (titleCounts.get(fieldLabel) ?? 0) > 1 && groupLabel && groupLabel !== pageLabel
                                            ? `${groupLabel} · ${fieldLabel}`
                                            : fieldLabel
                                    )
                                }
                                <TruncatedButton
                                    pressFeedback={false}
                                    label={entryLabel}
                                    class={["result-field", { active: _resultSelected(entry) }]}
                                    aria-current={_resultSelected(entry) ? "location" : undefined}
                                    aria-disabled={search.busy || undefined}
                                    onclick={() =>
                                    {
                                        if (!search.busy)
                                        {
                                            onNavigate(entry.pageId, entry.target);
                                        }
                                    }}
                                />
                            {/each}
                        </section>
                    {/each}
                {/if}
            {:else}
                <Button
                    pressFeedback={false}
                    class={{ active: selection === "general" }}
                    aria-current={selection === "general" ? "page" : undefined}
                    onclick={() => onNavigate("general", { kind: "page" })}
                >
                    {@render pageIcon("general")}{localization.text({ message: "settings-general" })}
                </Button>
                <h2 class="nav-heading">{localization.text({ message: "settings-extensions" })}</h2>
                {#each extensions as extension (extension.id)}
                    <TruncatedButton
                        pressFeedback={false}
                        label={text(extension.name, extension.resourceScope)}
                        class={{ active: selection === extension.id }}
                        aria-current={selection === extension.id ? "page" : undefined}
                        onclick={() => onNavigate(extension.id, { kind: "page" })}
                    >
                        {#snippet icon()}{@render pageIcon(extension.id)}{/snippet}
                    </TruncatedButton>
                {/each}
                <div class="nav-group-start">
                    <Button
                        pressFeedback={false}
                        class={{ active: selection === "about" }}
                        aria-current={selection === "about" ? "page" : undefined}
                        onclick={() => onNavigate("about", { kind: "page" })}
                    >
                        {@render pageIcon("about")}{localization.text({ message: "settings-about" })}
                    </Button>
                </div>
            {/if}
            <SelectionHighlight container={navigation} target={selectedButton} />
        </nav>
    </ScrollArea>
</Tooltip.Provider>

{#snippet pageIcon(page: string)}
    <span class="nav-icon" aria-hidden="true">
        {#if page === "general"}
            <MorphIcon
                icon="M5.4 1.8h13.2a3.6 3.6 0 0 1 3.6 3.6v13.2a3.6 3.6 0 0 1-3.6 3.6H5.4a3.6 3.6 0 0 1-3.6-3.6V5.4a3.6 3.6 0 0 1 3.6-3.6Z M1.8 7.8h20.4M8.4 7.8v14.4"
                size={20}
                strokeWidth={1.5}
            />
        {:else if page === "about"}
            <InfoIcon size={20} strokeWidth={1.5} />
        {:else}
            <ExtensionIcon src={extensions.find(extension => extension.id === page)?.iconUrl ?? ""} />
        {/if}
    </span>
{/snippet}

<style>
.search-field { display: grid; grid-template-columns: 16px minmax(0, 1fr) auto; flex-shrink: 0; align-items: center; gap: 8px; min-width: 0; height: 36px; margin: 0 4px; padding: 0 8px; border: 1px solid transparent; border-radius: var(--control-radius); background: var(--surface-selected); color: var(--text-secondary); font-size: 14px; transition: border-color var(--motion-control) var(--motion-ease), background-color var(--motion-control) var(--motion-ease); }
.search-field:focus-within { border-color: var(--accent); background: var(--control-surface); }
.search-field :global(.ui-input) { height: 100%; min-height: 0; padding: 0; font: inherit; }
/* The hidden shortcut keeps the accessory track measured in every input state. */
.search-accessory { display: grid; min-width: 24px; height: 24px; align-items: center; justify-items: end; }
.search-accessory > :global(*) { grid-area: 1 / 1; }
.search-clear { display: inline-flex; }
.search-shortcut { opacity: 0.7; pointer-events: none; user-select: none; }
.search-field:focus-within .search-shortcut, .search-field[data-state="filled"] .search-shortcut { opacity: 0; }
:global(:root[data-ui-active="false"]) .search-field { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .search-field { transition: none; }
}
nav { position: relative; isolation: isolate; display: flex; flex: 1; min-height: 0; flex-direction: column; gap: 2px; }
nav :global(button) { position: relative; z-index: 2; justify-content: flex-start; gap: var(--space-2); flex: 0 0 auto; width: 100%; min-height: var(--settings-nav-height); border: 0; border-radius: var(--control-radius); padding: 6px 10px; background: transparent; color: var(--text-secondary); text-align: left; font-size: var(--font-control); line-height: 20px; }
/* Hover uses foreground contrast; only SelectionHighlight paints a selection surface. */
nav :global(button:hover:not(:disabled, [aria-disabled="true"])), nav :global(button:focus-visible), nav :global(button.active) { background: transparent; color: var(--control-foreground); }
.nav-icon { --icon-size: var(--settings-nav-icon-size); display: grid; width: var(--settings-nav-icon-size); height: var(--settings-nav-icon-size); flex-shrink: 0; place-items: center; color: inherit; }
.nav-heading { display: flex; justify-content: space-between; margin: var(--space-5) 10px var(--space-2); color: var(--text-secondary); font-size: 12px; font-weight: var(--settings-heading-weight); }
.nav-group-start { margin-top: var(--space-5); }
.result-group + .result-group { margin-top: var(--space-3); }
.result-group h2 { margin: 0; font: inherit; }
.result-group :global(.result-field) { padding-left: calc(10px + var(--settings-nav-icon-size) + var(--space-2)); }
.search-message { white-space: pre-wrap; padding: 0 10px; color: var(--text-secondary); overflow-wrap: anywhere; }
</style>
