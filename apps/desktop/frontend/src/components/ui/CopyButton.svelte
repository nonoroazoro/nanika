<script lang="ts">
import { onDestroy } from "svelte";
import { fade } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import { copyText } from "../../bridge/copy-text";
import { localization } from "../../localization/state.svelte";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import Button from "./Button.svelte";
import MorphIcon from "../icons/MorphIcon.svelte";
import { check, copy } from "../icons/paths";

const { read, revision = "", label }: {
    read: () => Promise<string>;
    revision?: string;
    label?: string;
} = $props();
const motion = motionAvailability();
let resetCopy: ReturnType<typeof setTimeout> | undefined;
let disposed = false;
onDestroy(() =>
{
    disposed = true;
    clearTimeout(resetCopy);
});
let copiedRevision = $state<string | null>(null);
const copied = $derived(copiedRevision === revision);
let error = $state("");
async function _copy(): Promise<void>
{
    error = "";
    try
    {
        const currentRevision = revision;
        await copyText(read());
        if (disposed)
        {
            return;
        }
        copiedRevision = currentRevision;
        clearTimeout(resetCopy);
        resetCopy = setTimeout(() =>
        {
            copiedRevision = null;
        }, 1500);
    }
    catch (failure)
    {
        error = operationErrorText(
            operationFailure(failure, "textReadFailed"),
            localization.locale,
            value => localization.text(value)
        );
    }
}
</script>
<span class="copy-control">
    <Button
        class={copied ? "copy-button copied" : "copy-button"}
        aria-label={label ?? localization.text({ message: copied ? "conversation-code-copied" : "conversation-code-copy" })}
        title={localization.text({ message: copied ? "conversation-code-copied" : "conversation-code-copy" })}
        onclick={_copy}
    >
        <MorphIcon icon={copied ? check : copy} size={13} />
    </Button>
    {#if error}<span class="copy-error" role="alert" transition:fade={{ duration: $motion ? 140 : 0 }}>{
            error
        }</span>{/if}
</span>

<style>
.copy-control { position: relative; display: inline-flex; align-items: center; vertical-align: middle; }
:global(.ui-button.copy-button) { position: relative; width: 1.375rem; height: 1.375rem; min-width: 1.375rem; min-height: 1.375rem; padding: 0; margin-inline-start: 0; margin-inline-end: 0; border-radius: var(--control-radius); background: transparent; color: var(--text-tertiary); }
:global(.ui-button.copy-button)::after { content: ""; position: absolute; inset: -4px; }
@media (hover: hover) and (pointer: fine) {
    :global(.ui-button.copy-button:hover) { background: transparent; color: var(--accent); }
}
:global(.ui-button.copy-button:focus-visible) { background: var(--surface-hovered); color: var(--accent); }
:global(.ui-button.copy-button.copied) { color: var(--text-success); }
.copy-error { position: absolute; inset-inline-end: 0; bottom: calc(100% + var(--space-1)); z-index: 6; max-width: 16rem; padding: var(--space-1) var(--space-2); border: 1px solid var(--border-danger); border-radius: var(--control-radius); background: var(--surface-popup); box-shadow: var(--shadow-popup); color: var(--text-danger); font-size: var(--font-control); white-space: nowrap; }
</style>
