<script lang="ts">
import { Checkbox } from "bits-ui";
import CheckIcon from "../icons/CheckIcon.svelte";

const {
    checked,
    label,
    id,
    describedBy,
    disabled = false,
    busy = false,
    onChange
}: {
    checked: boolean;
    label: string;
    id?: string;
    describedBy?: string;
    disabled?: boolean;
    busy?: boolean;
    onChange: (checked: boolean) => void;
} = $props();
</script>

<Checkbox.Root
    {id}
    bind:checked={() => checked, onChange}
    disabled={disabled || busy}
    aria-busy={busy || undefined}
    aria-label={label}
    aria-describedby={describedBy}
    class="ui-checkbox"
>
    {#snippet children({ checked: isChecked })}
        <span class="checkbox-box" aria-hidden="true">
            <span class={["checkbox-mark", { visible: isChecked }]}>
                <CheckIcon size={11} strokeWidth={2.6} />
            </span>
        </span>
    {/snippet}
</Checkbox.Root>

<style>
:global(.ui-checkbox) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: #fff;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color var(--motion-control) var(--motion-ease);
}

.checkbox-box {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    box-sizing: border-box;
    border: 1px solid var(--control-border-hover, var(--border-window));
    border-radius: 4.5px;
    background: var(--control-surface, var(--surface-form));
    transition:
        background-color var(--motion-switch) var(--motion-ease),
        border-color var(--motion-switch) var(--motion-ease),
        transform var(--motion-control) var(--motion-ease);
}

.checkbox-mark {
    display: grid;
    place-items: center;
    opacity: 0;
    transform: scale(0.65);
    transition:
        opacity var(--motion-control) var(--motion-ease),
        transform var(--motion-control) var(--motion-ease);
}

.checkbox-mark.visible {
    opacity: 1;
    transform: scale(1);
}

:global(.ui-checkbox[data-state="checked"]) .checkbox-box {
    border-color: var(--accent);
    background: var(--accent);
}

:global(.ui-checkbox:focus-visible) {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
}

@media (hover: hover) and (pointer: fine) {
    :global(.ui-checkbox:not(:disabled):hover) .checkbox-box {
        border-color: var(--text-tertiary);
    }

    :global(.ui-checkbox[data-state="checked"]:not(:disabled):hover) .checkbox-box {
        border-color: color-mix(in srgb, var(--accent) 88%, #000);
        background: color-mix(in srgb, var(--accent) 88%, #000);
    }
}

:global(.ui-checkbox:not(:disabled):active) .checkbox-box {
    transform: scale(0.92);
}

:global(.ui-checkbox:disabled) {
    opacity: 0.45;
    cursor: default;
}

:global(.ui-checkbox[aria-busy="true"]) {
    opacity: 0.8;
    cursor: wait;
}

:global(:root[data-ui-active="false"]) :global(.ui-checkbox),
:global(:root[data-ui-active="false"]) .checkbox-box,
:global(:root[data-ui-active="false"]) .checkbox-mark {
    transition: none;
}

@media (prefers-reduced-motion: reduce) {
    :global(.ui-checkbox),
    .checkbox-box,
    .checkbox-mark {
        transition: none;
    }
}
</style>
