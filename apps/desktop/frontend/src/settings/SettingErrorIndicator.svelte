<script lang="ts">
import Button from "../components/ui/Button.svelte";
import { localization } from "../localization/state.svelte";
import SettingTooltip from "./SettingTooltip.svelte";

const { message, title, id }: {
    message: string;
    title: string;
    id?: string;
} = $props();
</script>

<span class="setting-error-indicator">
    <span class="sr-only" {id} role="alert">{message}</span>
    <SettingTooltip text={message} contentClass="is-error" disableHoverableContent={false}>
        {#snippet trigger(props)}
            <Button
                {...props}
                class="setting-error-trigger"
                pressFeedback={false}
                aria-label={localization.text({ message: "settings-error-label", args: { title } })}
            >
                <span class="setting-error-dot" aria-hidden="true"></span>
            </Button>
        {/snippet}
    </SettingTooltip>
</span>

<style>
.setting-error-indicator {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
}

:global(.ui-button.setting-error-trigger) {
    flex-shrink: 0;
    width: 1.375rem;
    height: 1.375rem;
    min-width: 1.375rem;
    min-height: 0;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
}

@media (hover: hover) and (pointer: fine) {
    :global(.ui-button.setting-error-trigger:hover) {
        background: var(--surface-danger-hover);
    }
}

:global(.ui-button.setting-error-trigger:focus-visible) {
    background: var(--surface-danger-hover);
}

.setting-error-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: var(--text-danger);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--text-danger) 18%, transparent);
    animation: setting-error-dot-enter 150ms cubic-bezier(0.23, 1, 0.32, 1);
}

@keyframes setting-error-dot-enter {
    from {
        opacity: 0;
        transform: scale(0.6);
    }
    to {
        opacity: 1;
        transform: scale(1);
    }
}

:global(:root[data-ui-active="false"]) .setting-error-dot {
    animation: none;
}

@media (prefers-reduced-motion: reduce) {
    .setting-error-dot {
        animation: none;
    }
}
</style>
