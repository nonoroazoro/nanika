<script lang="ts">
import { createAttachmentKey } from "svelte/attachments";
import { buttonMotion } from "../motion/style";
import { popupMotion } from "./popup-motion";
import ChevronDownIcon from "../icons/ChevronDownIcon.svelte";
import CheckIcon from "../icons/CheckIcon.svelte";
import { Select } from "bits-ui";
import ScrollArea from "./ScrollArea.svelte";
import { onMount } from "svelte";
import { uiActivity } from "../../ui/activity";

const motionKey = createAttachmentKey();

const { value, label, options, disabled = false, pending = false, alignLabel = false, onChange }: {
    value: string;
    label: string;
    options: { value: string; label: string; disabled?: boolean; group?: string; }[];
    disabled?: boolean;
    pending?: boolean;
    alignLabel?: boolean;
    onChange: (value: string) => void;
} = $props();
const groups = $derived.by(() =>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const grouped = new Map<string | undefined, typeof options>();
    for (const option of options)
    {
        const entries = grouped.get(option.group) ?? [];
        entries.push(option);
        grouped.set(option.group, entries);
    }
    return Array.from(grouped, ([groupLabel, entries]) => ({ label: groupLabel, entries }));
});
const contentId = $props.id();
let open = $state(false);
let triggerNode = $state<HTMLButtonElement | null>(null);
let contentNode = $state<HTMLDivElement | null>(null);
let labelOffset = $state(0);
$effect(() =>
{
    const trigger = triggerNode;
    const content = contentNode;
    if (!alignLabel || !open || !trigger || !content)
    {
        return;
    }
    const update = (): void =>
    {
        const anchorLabel = trigger.querySelector(".selected-label");
        const option = content.querySelector(".popup-item > span");
        if (!anchorLabel || !option)
        {
            return;
        }
        // Align text rather than differently padded popup and control surfaces.
        labelOffset = Math.round(
            anchorLabel.getBoundingClientRect().left - trigger.getBoundingClientRect().left
                - (option.getBoundingClientRect().left - content.getBoundingClientRect().left)
        );
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(trigger);
    observer.observe(content);
    return () => observer.disconnect();
});
const selected = $derived(options.find(option => option.value === value));
onMount(() =>
    uiActivity.subscribe(activity =>
    {
        if (!activity.visible || !activity.focused)
        {
            open = false;
        }
    })
);
</script>

{#snippet optionList()}
    {#each groups as group, index (index)}
        <Select.Group class="select-group">
            {#if group.label}<Select.GroupHeading class="select-group-heading">{group.label}</Select.GroupHeading>{/if}
            {#each group.entries as option (option.value)}
                <Select.Item
                    class="popup-item"
                    value={option.value}
                    label={option.label}
                    disabled={option.disabled || pending}
                >
                    <span>{option.label}</span>
                    {#if option.value === value}<CheckIcon size={14} strokeWidth={1.8} />{/if}
                </Select.Item>
            {/each}
        </Select.Group>
    {/each}
{/snippet}

<Select.Root type="single" {value} {disabled} items={options} onValueChange={onChange} bind:open loop>
    <!-- Pending writes disable choices, preserving the focused trigger during a locale update. -->
    <!-- Focus stays on the trigger while Bits highlights options via aria-activedescendant. -->
    <Select.Trigger
        bind:ref={triggerNode}
        {...{ [motionKey]: buttonMotion }}
        class="control-button select-trigger"
        role="combobox"
        aria-label={label}
        aria-busy={pending || undefined}
        aria-controls={open ? contentId : undefined}
    >
        <span class="selected-label" title={selected?.label ?? value}>{selected?.label ?? value}</span>
        <ChevronDownIcon size={16} />
    </Select.Trigger>
    {#if $uiActivity.visible && $uiActivity.focused}
        <Select.Portal>
            <Select.Content
                bind:ref={contentNode}
                {...{ [motionKey]: popupMotion }}
                id={contentId}
                class="popup-surface select-options"
                aria-label={label}
                sideOffset={4}
                collisionPadding={8}
                align={alignLabel ? "start" : "end"}
                alignOffset={alignLabel ? labelOffset : 0}
                preventScroll={false}
                style="min-width: var(--bits-select-anchor-width); max-height: min(var(--bits-select-content-available-height), calc(100vh - 16px));"
            >
                <Select.Viewport>
                    {#snippet child({ props })}
                        {#if options.length > 6}
                            <ScrollArea
                                class="select-options-scroll"
                                viewportProps={props}
                                style="max-height: min(calc(var(--bits-select-content-available-height) - 2px), calc(100vh - 16px - 2px)); flex: none;"
                            >
                                {@render optionList()}
                            </ScrollArea>
                        {:else}
                            <div {...props} class={["select-options-body", props.class]}>
                                {@render optionList()}
                            </div>
                        {/if}
                    {/snippet}
                </Select.Viewport>
            </Select.Content>
        </Select.Portal>
    {/if}
</Select.Root>

<style>
/* A pending selection and its translated label must share the same right-aligned field. */
:global(.select-trigger) { display: flex; justify-content: space-between; gap: var(--space-4); width: 160px; max-width: 100%; font-weight: 400; }
.selected-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
:global(.select-trigger svg) { color: var(--text-secondary); flex-shrink: 0; }
:global(.select-options) { padding: 0; --scrollbar-size: 10px; font-size: var(--font-control); line-height: var(--control-line-height); }
:global(.select-options-body) { padding: var(--popup-padding); max-height: min(calc(var(--bits-select-content-available-height) - 2px), calc(100vh - 16px - 2px)); overflow-y: auto; }
:global(.select-options-scroll) { padding-inline-end: calc(var(--scrollbar-size) + 3px); }
:global(.select-options-scroll > .scroll-viewport > .scroll-content) { padding: var(--popup-padding) 0 var(--popup-padding) var(--popup-padding); }
:global(.select-options-scroll > .scroll-track) { padding: var(--popup-padding) 0; }
:global(.select-options svg) { color: var(--accent); flex-shrink: 0; }
:global(.select-group + .select-group) { margin-top: .375rem; padding-top: .375rem; border-top: 1px solid var(--border-subtle); }
:global(.select-group-heading) { margin: 0; padding: .375rem var(--space-3) .25rem; color: var(--text-primary); font-size: .75rem; font-weight: 650; letter-spacing: .04em; }
</style>
