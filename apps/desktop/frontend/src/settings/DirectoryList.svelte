<script lang="ts">
import { localization } from "../localization/state.svelte";
import type { OperationError } from "../generated/OperationError";
import { operationErrorText, operationFailure } from "../localization/operation-errors";

import PlusIcon from "../components/icons/PlusIcon.svelte";
import FolderIcon from "../components/icons/FolderIcon.svelte";
import CircleMinusIcon from "../components/icons/CircleMinusIcon.svelte";
import ScrollArea from "../components/ui/ScrollArea.svelte";
import Button from "../components/ui/Button.svelte";
import SettingErrorIndicator from "./SettingErrorIndicator.svelte";
import SettingHint from "./SettingHint.svelte";
import { onDestroy } from "svelte";

const {
    paths,
    maximum,
    title,
    label,
    titleId,
    errorId,
    invalid = false,
    description,
    errorMessage = null,
    onPick,
    onChange
}: {
    paths: string[];
    maximum: number;
    title?: string;
    label: string;
    titleId: string;
    errorId?: string;
    invalid?: boolean;
    description?: string | null;
    errorMessage?: string | null;
    onPick: () => Promise<string | null>;
    onChange: (paths: string[]) => void;
} = $props();
let picking = false;
let error = $state<OperationError | null>(null);
const activeError = $derived(
    errorMessage
        ?? (error
            ? operationErrorText(error, localization.locale, value => localization.text(value))
            : null)
);
const pathId = $props.id();
const resolvedErrorId = $derived(activeError ? (errorId ?? `${pathId}-error`) : undefined);
let active = true;
$effect(() =>
{
    if (errorMessage)
    {
        error = null;
    }
});
onDestroy(() =>
{
    active = false;
});

async function add(): Promise<void>
{
    if (picking || paths.length >= maximum)
    {
        return;
    }
    picking = true;
    error = null;
    try
    {
        const path = await onPick();
        // Closing or switching the form must not apply a late picker result.
        if (active && path !== null && !paths.includes(path))
        {
            onChange([...paths, path]);
        }
    }
    catch (cause)
    {
        if (active)
        {
            console.error("Folder could not be added", cause);
            error = operationFailure(cause, "directoryPickerFailed");
        }
    }
    finally
    {
        if (active)
        {
            picking = false;
        }
    }
}
</script>

<div
    class="directories"
    class:invalid
    role="group"
    aria-labelledby={titleId}
    aria-describedby={resolvedErrorId}
>
    <div class="directory-toolbar">
        <div class="copy">
            <div class="copy-title">
                <h3 id={titleId}>{title ?? label}</h3>
                {#if description}<SettingHint {description} title={title ?? label} />{/if}
                {#if activeError}<SettingErrorIndicator
                        id={resolvedErrorId}
                        title={title ?? label}
                        message={activeError}
                    />{/if}
            </div>
        </div>
        <Button
            variant="outline"
            size="action"
            disabled={paths.length >= maximum}
            onclick={() =>
            {
                void add();
            }}
        >
            <PlusIcon size={16} strokeWidth={1.6} />
            {localization.text({ message: "settings-folder-add" })}
        </Button>
    </div>
    {#if paths.length > 0}
        {#snippet directoryItems()}
            <div class="directory-items">
                {#each paths as path, index (index)}
                    <div class="directory">
                        <FolderIcon size={18} strokeWidth={1.6} />
                        <span class="path" id={`${pathId}-${index}`} title={path}>{path}</span>
                        <Button
                            class="remove-folder"
                            aria-label={localization.text({ message: "settings-folder-remove" })}
                            aria-describedby={`${pathId}-${index}`}
                            title={localization.text({ message: "settings-folder-remove" })}
                            onclick={() =>
                            {
                                error = null;
                                onChange(paths.filter((_, position) => position !== index));
                            }}
                        >
                            <CircleMinusIcon size={18} strokeWidth={1.6} />
                        </Button>
                    </div>
                {/each}
            </div>
        {/snippet}
        <div class="directory-list">
            {#if paths.length > 7}
                <ScrollArea style="max-height: 320px; flex: none;">{@render directoryItems()}</ScrollArea>
            {:else}
                {@render directoryItems()}
            {/if}
        </div>
    {/if}
</div>

<style>
.directories { display: grid; gap: var(--space-2); }
.directories.invalid .directory-list { border-top-color: var(--border-danger); }
.directories.invalid .directory-toolbar :global(.control-button) { border-color: var(--border-danger); }
.directory-toolbar { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.copy { min-width: 0; }
.copy-title { display: inline-flex; align-items: center; gap: 4px; max-width: 100%; min-width: 0; }
h3 { margin: 0; min-width: 0; overflow-wrap: anywhere; font-size: var(--settings-label-size); line-height: var(--settings-label-line-height); font-weight: 400; }
.directory-list { border-top: 1px solid var(--border-subtle); padding-top: var(--space-2); }
.directory-items { display: grid; gap: var(--space-1); }
.directory { display: flex; align-items: center; gap: var(--space-2); min-width: 0; padding: 2px 2px 2px 6px; border-radius: var(--control-radius); transition: background-color var(--motion-control) var(--motion-ease); }
@media (hover: hover) and (pointer: fine) {
  .directory:hover { background: var(--surface-hovered); }
}
:global(:root[data-ui-active="false"]) .directory { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .directory { transition: none; }
}
.directory > :global(svg) { flex-shrink: 0; color: var(--text-secondary); }
.path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; -webkit-user-select: text; user-select: text; }
.directory :global(button) { flex-shrink: 0; }
.directories :global(.remove-folder) { width: 32px; height: 32px; padding: 7px; border-radius: var(--control-radius); color: var(--text-danger); }
.directories :global(.remove-folder:hover:not(:disabled)) { background: var(--surface-danger-hover); color: var(--text-danger); }
.directories :global(.remove-folder:focus-visible) { background: var(--surface-danger-hover); }
</style>
