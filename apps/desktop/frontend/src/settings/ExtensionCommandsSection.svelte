<script lang="ts">
import { Tooltip } from "bits-ui";
import ExtensionIcon from "../components/extensions/ExtensionIcon.svelte";
import ActionSymbol from "../components/extensions/ActionSymbol.svelte";
import CheckIcon from "../components/icons/CheckIcon.svelte";
import SearchIcon from "../components/icons/SearchIcon.svelte";
import XIcon from "../components/icons/XIcon.svelte";
import Checkbox from "../components/ui/Checkbox.svelte";
import { operationErrorText } from "../localization/operation-errors";
import { localization } from "../localization/state.svelte";
import { settingsAnchor } from "./anchor";
import SettingErrorIndicator from "./SettingErrorIndicator.svelte";
import SettingHint from "./SettingHint.svelte";

import type { OperationError } from "../generated/OperationError";
import type { RuntimeExtensionCommand } from "../generated/RuntimeExtensionCommand";
import type { TargetPlatform } from "../generated/TargetPlatform";
import type { ExtensionPresentation } from "../localization/ExtensionPresentation";

const {
    extensionId,
    resourceOrigin = "",
    platform,
    commands,
    presentation,
    disabled = false,
    busyCommands,
    commandErrors,
    onSaveCommand
}: {
    extensionId: string;
    resourceOrigin?: string;
    platform: TargetPlatform | null;
    commands: RuntimeExtensionCommand[];
    presentation: ExtensionPresentation;
    disabled?: boolean;
    busyCommands: ReadonlySet<string>;
    commandErrors: ReadonlyMap<string, OperationError>;
    onSaveCommand: (
        command: string,
        patch: { enabled?: boolean; requireConfirmation?: boolean; }
    ) => Promise<void>;
} = $props();

let query = $state("");

const normalizedQuery = $derived(query.trim().toLowerCase());
const enabledCount = $derived(commands.filter(command => command.enabled).length);
const hasHidden = $derived(enabledCount < commands.length);
const filtered = $derived.by(() =>
{
    if (!normalizedQuery)
    {
        return commands;
    }
    return commands.filter(command =>
    {
        if (command.command.toLowerCase().includes(normalizedQuery))
        {
            return true;
        }
        for (const locale of ["en", "zh-Hans"] as const)
        {
            if (
                presentation.text(command.title, locale).toLowerCase().includes(normalizedQuery)
                || presentation.text(command.description, locale).toLowerCase().includes(normalizedQuery)
            )
            {
                return true;
            }
        }
        return false;
    });
});

/** Clear the inline filter so sidebar search can scroll directly to a hidden-by-filter command. */
export function clearFilter(): boolean
{
    if (!query)
    {
        return false;
    }
    query = "";
    return true;
}

function _iconUrl(path: string): string
{
    return `${resourceOrigin}/${extensionId}/package/${path}`;
}
</script>

<section
    class="configuration-group commands-section"
    aria-labelledby="extension-commands-heading"
>
    <div class="commands-heading">
        <h2 id="extension-commands-heading">
            {localization.text({ message: "settings-commands" })}
        </h2>
        <span class={["commands-count", { filtered: hasHidden }]}>
            {
                localization.text({
                    message: "settings-commands-enabled-count",
                    args: { enabled: enabledCount, total: commands.length }
                })
            }
        </span>
    </div>
    <div class="fields commands-card">
        <div class="commands-filter">
            <span class="filter-icon" aria-hidden="true">
                <SearchIcon size={14} strokeWidth={1.7} />
            </span>
            <input
                type="search"
                class="filter-input"
                bind:value={query}
                aria-label={localization.text({ message: "settings-commands-filter-label" })}
                placeholder={localization.text({ message: "settings-commands-filter" })}
                spellcheck="false"
                autocomplete="off"
            />
            {#if query}
                <button
                    type="button"
                    class="filter-clear"
                    aria-label={localization.text({ message: "settings-commands-filter-clear" })}
                    onclick={() =>
                    {
                        query = "";
                    }}
                >
                    <XIcon size={13} strokeWidth={1.8} />
                </button>
            {/if}
        </div>
        {#if filtered.length === 0}
            <div class="commands-empty" role="status">
                {localization.text({ message: "settings-commands-empty" })}
            </div>
        {:else}
            {#each filtered as command (command.command)}
                {const title = $derived(presentation.text(command.title, localization.locale))}
                {const description = $derived(presentation.text(command.description, localization.locale))}
                {const isBusy = $derived(busyCommands.has(command.command))}
                {const error = $derived(commandErrors.get(command.command))}
                {const errorId = $derived(error ? `error-command-${command.command}` : undefined)}
                <div
                    class={["command-row settings-search-target", { "is-hidden": !command.enabled }]}
                    id={settingsAnchor(extensionId, { kind: "command", key: command.command })}
                >
                    <div class="command-leading">
                        <span class="command-icon" aria-hidden="true">
                            {#if command.icon}
                                <ActionSymbol name={command.icon} {platform} />
                            {:else if command.packageIcon && resourceOrigin}
                                <ExtensionIcon src={_iconUrl(command.packageIcon)} />
                            {/if}
                        </span>
                        <div class="command-copy">
                            <span class="command-title">{title}</span>
                            <SettingHint {description} {title} />
                            {#if error}
                                <SettingErrorIndicator
                                    id={errorId}
                                    {title}
                                    message={operationErrorText(
                                        error,
                                        localization.locale,
                                        value => localization.text(value)
                                    )}
                                />
                            {/if}
                        </div>
                    </div>
                    <div class="command-controls">
                        {#if command.confirmable}
                            <Tooltip.Root>
                                <Tooltip.Trigger>
                                    {#snippet child({ props })}
                                        <button
                                            {...props}
                                            type="button"
                                            class={["confirm-pill", { active: command.requireConfirmation }]}
                                            aria-pressed={command.requireConfirmation}
                                            aria-label={localization.text({
                                                message: "settings-command-confirm-label",
                                                args: { name: title }
                                            })}
                                            aria-describedby={errorId}
                                            disabled={disabled || !command.enabled || isBusy}
                                            aria-busy={isBusy || undefined}
                                            onclick={() =>
                                            {
                                                void onSaveCommand(command.command, {
                                                    requireConfirmation: !command.requireConfirmation
                                                });
                                            }}
                                        >
                                            <span class="confirm-indicator" aria-hidden="true">
                                                {#if command.requireConfirmation}
                                                    <CheckIcon size={11} strokeWidth={2.4} />
                                                {:else}
                                                    <span class="confirm-dot"></span>
                                                {/if}
                                            </span>
                                            <span>{localization.text({ message: "settings-command-confirm" })}</span>
                                        </button>
                                    {/snippet}
                                </Tooltip.Trigger>
                                <Tooltip.Portal>
                                    <Tooltip.Content class="setting-tooltip" side="top" sideOffset={6}>
                                        {localization.text({ message: "settings-command-confirm-hint" })}
                                    </Tooltip.Content>
                                </Tooltip.Portal>
                            </Tooltip.Root>
                        {/if}
                        <Tooltip.Root>
                            <Tooltip.Trigger>
                                {#snippet child({ props })}
                                    <span {...props} class="visibility-control">
                                        <Checkbox
                                            checked={command.enabled}
                                            label={localization.text({
                                                message: "settings-command-show-label",
                                                args: { name: title }
                                            })}
                                            describedBy={errorId}
                                            {disabled}
                                            busy={isBusy}
                                            onChange={enabled =>
                                            {
                                                void onSaveCommand(command.command, { enabled });
                                            }}
                                        />
                                    </span>
                                {/snippet}
                            </Tooltip.Trigger>
                            <Tooltip.Portal>
                                <Tooltip.Content class="setting-tooltip" side="top" sideOffset={6}>
                                    {localization.text({ message: "settings-command-show-hint" })}
                                </Tooltip.Content>
                            </Tooltip.Portal>
                        </Tooltip.Root>
                    </div>
                </div>
            {/each}
        {/if}
    </div>
</section>

<style>
.commands-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    margin: 0 0 var(--space-2);
}

.commands-heading h2 {
    margin: 0;
    font-size: var(--settings-description-size);
    line-height: var(--settings-description-line-height);
    color: var(--text-secondary);
    font-weight: var(--settings-heading-weight);
}

.commands-count {
    font-size: 11px;
    line-height: 16px;
    padding: 0 7px;
    border-radius: 999px;
    color: var(--text-tertiary);
    background: var(--surface-selected);
    font-variant-numeric: tabular-nums;
}

.commands-count.filtered {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
}

.commands-filter {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-4);
    height: 38px;
    border-bottom: 1px solid var(--border-subtle);
}

.filter-icon {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--text-tertiary);
}

.filter-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--settings-label-size);
    outline: none;
}

.filter-input::placeholder {
    color: var(--text-tertiary);
}

.filter-input::-webkit-search-cancel-button {
    display: none;
}

.filter-clear {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-tertiary);
    cursor: pointer;
    flex-shrink: 0;
    transition:
        color var(--motion-control) var(--motion-ease),
        background-color var(--motion-control) var(--motion-ease);
}

@media (hover: hover) and (pointer: fine) {
    .filter-clear:hover {
        color: var(--text-primary);
        background: var(--surface-hovered);
    }
}

.filter-clear:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 0;
}

.commands-empty {
    padding: var(--space-5) var(--space-4);
    text-align: center;
    color: var(--text-secondary);
    font-size: var(--settings-description-size);
}

.command-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    min-height: 46px;
    padding: 8px var(--space-4);
}

.command-row + .command-row {
    border-top: 1px solid var(--border-subtle);
}

.command-leading {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex: 1;
    transition: opacity var(--motion-control) var(--motion-ease);
}

.command-row.is-hidden .command-leading {
    opacity: 0.52;
}

.command-icon {
    --icon-size: 24px;
    --action-symbol-size: 13px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    flex-shrink: 0;
}

.command-copy {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 100%;
}

.command-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--settings-label-size);
    line-height: var(--settings-label-line-height);
    color: var(--text-primary);
}

.command-controls {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
}

.confirm-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border: 1px solid var(--control-border, var(--border-subtle));
    border-radius: 999px;
    background: transparent;
    color: var(--text-tertiary);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    transition:
        color var(--motion-control) var(--motion-ease),
        background-color var(--motion-control) var(--motion-ease),
        border-color var(--motion-control) var(--motion-ease);
}

.confirm-pill.active {
    border-color: color-mix(in srgb, var(--accent) 34%, transparent);
    background: color-mix(in srgb, var(--accent) 11%, transparent);
    color: var(--accent);
}

.confirm-indicator {
    display: grid;
    place-items: center;
    width: 11px;
    height: 11px;
    flex-shrink: 0;
}

.confirm-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.45;
}

@media (hover: hover) and (pointer: fine) {
    .confirm-pill:not(:disabled):hover {
        border-color: var(--control-border-hover, var(--border-window));
        background: var(--surface-hovered);
        color: var(--text-primary);
    }

    .confirm-pill.active:not(:disabled):hover {
        border-color: color-mix(in srgb, var(--accent) 48%, transparent);
        background: color-mix(in srgb, var(--accent) 16%, transparent);
        color: var(--accent);
    }
}

.confirm-pill:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
}

.confirm-pill:disabled {
    opacity: 0.42;
    cursor: default;
}

.visibility-control {
    display: inline-flex;
    align-items: center;
}

:global(:root[data-ui-active="false"]) :is(.command-leading, .confirm-pill, .filter-clear) {
    transition: none;
}

@media (prefers-reduced-motion: reduce) {
    .command-leading,
    .confirm-pill,
    .filter-clear {
        transition: none;
    }
}
</style>
