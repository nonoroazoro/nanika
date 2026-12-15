<script lang="ts">
import { Tooltip } from "bits-ui";
import { onMount } from "svelte";

import { uiActivity } from "../ui/activity";

import type { Snippet } from "svelte";

let {
    open = $bindable(false),
    disabled = false,
    disableHoverableContent = true,
    disableCloseOnTriggerClick = true,
    contentClass = "",
    text = "",
    triggerDisabled = false,
    onTriggerClick,
    trigger
}: {
    open?: boolean;
    disabled?: boolean;
    disableHoverableContent?: boolean;
    disableCloseOnTriggerClick?: boolean;
    contentClass?: string | Array<string | false | null | undefined>;
    text?: string | null;
    triggerDisabled?: boolean;
    onTriggerClick?: (event: MouseEvent) => void;
    trigger: Snippet<[Record<string, unknown>]>;
} = $props();

const active = $derived($uiActivity.visible && $uiActivity.focused);
const canOpen = $derived(active && !disabled);

onMount(() =>
    uiActivity.subscribe(activity =>
    {
        if (!activity.visible || !activity.focused)
        {
            open = false;
        }
    })
);

function _setOpen(next: boolean): void
{
    open = next && canOpen;
}
</script>

<Tooltip.Root
    bind:open={() => open && canOpen, _setOpen}
    disabled={!canOpen}
    {disableHoverableContent}
    {disableCloseOnTriggerClick}
>
    <Tooltip.Trigger
        disabled={triggerDisabled}
        onclick={event =>
        {
            if (disableCloseOnTriggerClick && !onTriggerClick)
            {
                _setOpen(true);
            }
            onTriggerClick?.(event);
        }}
    >
        {#snippet child({ props })}
            {@render trigger(props)}
        {/snippet}
    </Tooltip.Trigger>
    {#if canOpen}
        <Tooltip.Portal>
            <Tooltip.Content
                role="tooltip"
                class={["setting-tooltip", contentClass]}
                side="top"
                sideOffset={6}
                collisionPadding={12}
            >
                {text}
            </Tooltip.Content>
        </Tooltip.Portal>
    {/if}
</Tooltip.Root>
