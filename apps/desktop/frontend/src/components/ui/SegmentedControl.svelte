<script lang="ts" generics="T extends string">
import { createAttachmentKey } from "svelte/attachments";
import { SvelteMap } from "svelte/reactivity";
import { RadioGroup, Tooltip } from "bits-ui";

import { Motion } from "../motion/Motion";
import { styleMotion } from "../motion/style";
import { uiActivity } from "../../ui/activity";

import type { SegmentedOption } from "../../types/SegmentedOption";

const motionKey = createAttachmentKey();
const itemMotion = styleMotion({ properties: ["color"] });

let {
    id,
    class: className,
    ref = $bindable<HTMLDivElement | null>(null),
    value,
    label,
    describedBy,
    options,
    disabled = false,
    pending = false,
    compact = false,
    preserveFocus = false,
    onChange
}: {
    id?: string;
    class?: string;
    ref?: HTMLDivElement | null;
    value: T;
    label: string;
    describedBy?: string;
    options: SegmentedOption<T>[];
    disabled?: boolean;
    pending?: boolean;
    compact?: boolean;
    preserveFocus?: boolean;
    onChange: (value: T) => void;
} = $props();
let indicator = $state<HTMLSpanElement>();
let ready = $state(false);
let tooltipOption = $state<T | null>(null);
const active = $derived($uiActivity.visible && $uiActivity.focused);
const items = new SvelteMap<T, HTMLButtonElement>();
const labels = new SvelteMap<T, HTMLSpanElement>();
const selectedItem = $derived(items.get(value) ?? null);

$effect(() =>
{
    if (!active)
    {
        tooltipOption = null;
    }
});

$effect(() =>
{
    const element = indicator;
    if (!element)
    {
        return;
    }
    const motion = new Motion(element);
    let placed = false;
    let previousTarget: HTMLElement | null = null;
    let lastGeometry: { transform: string; width: string; } | null = null;
    $effect(() =>
    {
        const owner = ref;
        const target = selectedItem;
        const layout = options.map(option => `${option.label}:${option.iconOnly ? 1 : 0}:${compact ? 1 : 0}`).join(
            "\0"
        );
        void layout;
        if (!owner || !target || !owner.contains(target))
        {
            ready = false;
            return;
        }
        const targetChanged = previousTarget !== null && previousTarget !== target;
        const snap = !placed || !targetChanged || !$uiActivity.visible;
        lastGeometry = _place(owner, target, motion, snap, lastGeometry);
        previousTarget = target;
        placed = true;
        ready = true;
        const observer = new ResizeObserver(() =>
        {
            lastGeometry = _place(owner, target, motion, true, lastGeometry);
        });
        observer.observe(owner);
        observer.observe(target);
        return () => observer.disconnect();
    });
    return () =>
    {
        motion.destroy();
    };
});

function _place(
    owner: HTMLElement,
    target: HTMLElement,
    motion: Motion,
    snap: boolean,
    previous: { transform: string; width: string; } | null
): { transform: string; width: string; }
{
    const bounds = owner.getBoundingClientRect();
    const rect = target.getBoundingClientRect();
    const scale = owner.offsetWidth > 0 && bounds.width > 0 ? bounds.width / owner.offsetWidth : 1;
    const x = Math.round(((rect.left - bounds.left) / scale - owner.clientLeft + owner.scrollLeft) * 2) / 2;
    const width = Math.round((rect.width / scale) * 2) / 2;
    const next = {
        transform: `translate3d(${x}px, 0px, 0px)`,
        width: `${width}px`
    };
    if (previous && previous.transform === next.transform && previous.width === next.width)
    {
        return previous;
    }
    motion.to(next, "--motion-switch", snap);
    return next;
}

function _setTooltipOpen(optionValue: T, next: boolean): void
{
    const labelElement = labels.get(optionValue);
    tooltipOption = next && active && Boolean(labelElement && labelElement.scrollWidth > labelElement.clientWidth + 1)
        ? optionValue
        : null;
}
</script>

<Tooltip.Provider>
    <RadioGroup.Root
        {id}
        bind:ref
        bind:value={() => value, next =>
        {
            if (!pending && next !== value)
            {
                onChange(next as T);
            }
        }}
        orientation="horizontal"
        loop
        {disabled}
        readonly={pending}
        aria-label={label}
        aria-describedby={describedBy}
        aria-busy={pending || undefined}
        data-ready={ready ? "" : undefined}
        data-compact={compact ? "" : undefined}
        class={["segmented-control", className]}
    >
        <span class="segmented-indicator" bind:this={indicator} aria-hidden="true"></span>
        {#each options as option (option.value)}
            {const iconOnly = $derived(Boolean(option.iconOnly && option.icon))}
            <Tooltip.Root
                bind:open={() => tooltipOption === option.value && active, next => _setTooltipOpen(option.value, next)}
                disabled={!active || iconOnly}
            >
                <Tooltip.Trigger disabled={Boolean(option.disabled || !active || iconOnly)}>
                    {#snippet child({ props })}
                        {const itemTabIndex = $derived(typeof props.tabindex === "number" ? props.tabindex : undefined)}
                        <RadioGroup.Item
                            {...props}
                            value={option.value}
                            disabled={option.disabled}
                            tabindex={preserveFocus ? -1 : itemTabIndex}
                            aria-label={iconOnly ? option.label : undefined}
                            title={iconOnly ? option.label : undefined}
                            data-icon-only={iconOnly ? "" : undefined}
                            class="segmented-item"
                            {...{ [motionKey]: itemMotion }}
                            onmousedown={preserveFocus
                            ? event =>
                            {
                                event.preventDefault();
                            }
                            : undefined}
                            bind:ref={() => items.get(option.value) ?? null, element =>
                            {
                                if (element instanceof HTMLButtonElement)
                                {
                                    items.set(option.value, element);
                                }
                                else
                                {
                                    items.delete(option.value);
                                }
                            }}
                        >
                            <span class="segmented-content">
                                {#if option.icon}
                                    {const Icon = $derived(option.icon)}
                                    <Icon size={14} strokeWidth={1.85} class="segmented-icon" />
                                {/if}
                                {#if !iconOnly}
                                    <span
                                        class="segmented-label"
                                        bind:this={() => labels.get(option.value), element =>
                                        {
                                            if (element instanceof HTMLSpanElement)
                                            {
                                                labels.set(option.value, element);
                                            }
                                            else
                                            {
                                                labels.delete(option.value);
                                            }
                                        }}
                                    >{option.label}</span>
                                {/if}
                            </span>
                        </RadioGroup.Item>
                    {/snippet}
                </Tooltip.Trigger>
                {#if active && !iconOnly}
                    <Tooltip.Portal>
                        <Tooltip.Content
                            role="tooltip"
                            class="truncated-label-tooltip"
                            side="bottom"
                            sideOffset={4}
                            collisionPadding={8}
                        >
                            {option.label}
                        </Tooltip.Content>
                    </Tooltip.Portal>
                {/if}
            </Tooltip.Root>
        {/each}
    </RadioGroup.Root>
</Tooltip.Provider>

<style>
:global(.segmented-control) { --segment-inset: 2px; position: relative; isolation: isolate; display: inline-flex; align-items: stretch; gap: 2px; min-width: 0; height: var(--control-height); max-width: 100%; overflow-x: auto; scrollbar-width: none; padding: var(--segment-inset); border: 1px solid var(--segmented-border); border-radius: calc(var(--control-radius) + var(--segment-inset)); background: var(--segmented-surface); }
:global(.segmented-control)::-webkit-scrollbar { display: none; }
.segmented-indicator { position: absolute; z-index: 0; top: var(--segment-inset); bottom: var(--segment-inset); left: 0; border-radius: var(--control-radius); background: var(--segmented-thumb); box-shadow: inset 0 0 0 1px var(--segmented-thumb-border), var(--segmented-thumb-shadow); opacity: 0; pointer-events: none; contain: layout style; }
:global(.segmented-control[data-ready]) .segmented-indicator { opacity: 1; }
:global(.segmented-control:not([data-ready]) .segmented-item[data-state="checked"]) { background: var(--segmented-thumb); box-shadow: inset 0 0 0 1px var(--segmented-thumb-border), var(--segmented-thumb-shadow); }
:global(.segmented-item) { position: relative; z-index: 1; flex: 0 1 auto; min-width: 0; min-height: 0; max-width: 100%; height: 100%; padding: 0 10px; border: 0; border-radius: var(--control-radius); background: transparent; color: var(--text-secondary); font-size: var(--font-control); font-weight: 500; line-height: 1; white-space: nowrap; cursor: pointer; }
:global(.segmented-control[data-compact] .segmented-item) { padding: 0 var(--space-2); }
:global(.segmented-item[data-icon-only]) { padding: 0 7px; }
:global(.segmented-item:hover:not(:disabled)) { background: transparent; }
:global(.segmented-item[data-state="checked"]) { color: var(--text-primary); }
@media (hover: hover) and (pointer: fine) {
  :global(.segmented-item:hover:not(:disabled, [data-readonly], [data-state="checked"])) { color: var(--text-primary); }
}
:global(.segmented-item:focus-visible) { background: var(--surface-selected); }
:global(.segmented-item:disabled) { opacity: 0.5; cursor: default; }
:global(.segmented-control[aria-busy="true"] .segmented-item:not(:disabled)) { opacity: 1; cursor: pointer; }
.segmented-content { display: inline-flex; align-items: center; justify-content: center; gap: 5px; min-width: 0; max-width: 100%; transform: scale(1); transition: transform var(--motion-enter) var(--motion-ease); }
:global(.segmented-item:active:not(:disabled, [data-readonly], [data-state="checked"])) .segmented-content { transform: scale(0.97); }
.segmented-content :global(.segmented-icon) { flex-shrink: 0; }
.segmented-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
:global(:root[data-ui-active="false"]) .segmented-content { transform: none; transition: none; }
@media (prefers-reduced-motion: reduce) {
  .segmented-content { transform: none; transition: none; }
}
</style>
