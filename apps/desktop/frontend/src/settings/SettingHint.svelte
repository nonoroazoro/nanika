<script lang="ts">
import InfoIcon from "../components/icons/InfoIcon.svelte";
import Button from "../components/ui/Button.svelte";
import { localization } from "../localization/state.svelte";
import SettingTooltip from "./SettingTooltip.svelte";

const { description, title }: {
    description: string;
    title: string;
} = $props();
</script>

<SettingTooltip text={description}>
    {#snippet trigger(props)}
        <Button
            {...props}
            class="setting-hint-trigger"
            pressFeedback={false}
            aria-label={localization.text({ message: "settings-hint-label", args: { title } })}
        >
            <InfoIcon size={13} strokeWidth={1.7} />
        </Button>
    {/snippet}
</SettingTooltip>

<style>
:global(.ui-button.setting-hint-trigger) {
    flex-shrink: 0;
    width: 1.375rem;
    height: 1.375rem;
    min-width: 1.375rem;
    min-height: 0;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-tertiary);
}

@media (hover: hover) and (pointer: fine) {
    :global(.ui-button.setting-hint-trigger:hover) {
        background: var(--surface-hovered);
        color: var(--text-secondary);
    }
}

:global(.ui-button.setting-hint-trigger:focus-visible) {
    background: var(--surface-selected);
    color: var(--text-primary);
}
</style>
