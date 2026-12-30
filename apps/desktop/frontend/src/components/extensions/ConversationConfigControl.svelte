<script lang="ts">
import { Popover } from "bits-ui";
import { createAttachmentKey } from "svelte/attachments";
import { tick } from "svelte";

import { localization } from "../../localization/state.svelte";
import CheckIcon from "../icons/CheckIcon.svelte";
import ChevronDownIcon from "../icons/ChevronDownIcon.svelte";
import ChevronLeftIcon from "../icons/ChevronLeftIcon.svelte";
import ChevronRightIcon from "../icons/ChevronRightIcon.svelte";
import { buttonMotion } from "../motion/style";
import { popupMotion } from "../ui/popup-motion";
import ScaleSlider from "../ui/ScaleSlider.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import SegmentedControl from "../ui/SegmentedControl.svelte";
import Switch from "../ui/Switch.svelte";
import { selectedControlLabel, summarizeConfigControls } from "./conversation-config";

import type { ConversationSelect } from "../../generated/ConversationSelect";
import type { TextPresentation } from "../../localization/TextPresentation";

const motionKey = createAttachmentKey();

const {
    controls,
    presentation,
    active = true,
    onSelect
}: {
    controls: readonly ConversationSelect[];
    presentation: TextPresentation;
    active?: boolean;
    onSelect: (controlId: string, value: string) => void;
} = $props();

let open = $state(false);
let drillId = $state<string | null>(null);
let rovingValue = $state<string | null>(null);
let pointerMode = $state(false);
let lastPointer = { x: Number.NaN, y: Number.NaN };
let triggerNode = $state<HTMLElement | null>(null);
let popoverNode = $state<HTMLDivElement | null>(null);
const contentId = $props.id();

const renderText = (value: ConversationSelect["title"]): string => presentation.text(value, localization.locale);

const summary = $derived(summarizeConfigControls(controls, renderText));
const selectControls = $derived(summary.selectControls);
const inlineControls = $derived(summary.inlineControls);
const primary = $derived(summary.primary);
const useDrillDown = $derived(summary.useDrillDown);
const activeDrill = $derived(useDrillDown ? selectControls.find(control => control.id === drillId) ?? null : null);

const primaryTitle = $derived(summary.primaryTitle);
const primarySelected = $derived(summary.primarySelected);
const secondaryBadges = $derived(summary.secondaryBadges);
const triggerTooltip = $derived(
    [primarySelected, ...secondaryBadges].filter(Boolean).join(" · ")
);
const anyDisabled = $derived(controls.length === 0 || controls.every(control => !control.enabled));

export function focusTrigger(): boolean
{
    if (!triggerNode?.isConnected || anyDisabled)
    {
        return false;
    }
    triggerNode.focus({ preventScroll: true });
    return document.activeElement === triggerNode;
}

export function hasFocus(): boolean
{
    const current = document.activeElement;
    return Boolean(current && (triggerNode?.contains(current) || popoverNode?.contains(current)));
}

function _groupedOptions(control: ConversationSelect): Array<{
    groupLabel: string | undefined;
    options: ConversationSelect["options"];
}>
{
    // eslint-disable-next-line svelte/prefer-svelte-reactivity
    const grouped = new Map<string | undefined, ConversationSelect["options"]>();
    for (const option of control.options)
    {
        const groupLabel = option.group ? renderText(option.group) : undefined;
        const list = grouped.get(groupLabel) ?? [];
        list.push(option);
        grouped.set(groupLabel, list);
    }
    return Array.from(grouped, ([groupLabel, options]) => ({ groupLabel, options }));
}

function _pickOption(control: ConversationSelect, value: string): void
{
    rovingValue = null;
    if (value !== control.selectedValue)
    {
        onSelect(control.id, value);
    }
}

function _focusPopoverFallback(): void
{
    if (!popoverNode?.isConnected)
    {
        return;
    }
    const candidate = popoverNode.querySelector<HTMLElement>(".config-drill-row:not(:disabled)")
        ?? popoverNode.querySelector<HTMLElement>("[role='option'][tabindex='0']:not(:disabled)")
        ?? popoverNode.querySelector<HTMLElement>("[role='option']:not(:disabled)")
        ?? popoverNode.querySelector<HTMLElement>("[role='slider']:not([aria-disabled='true'])")
        ?? popoverNode.querySelector<HTMLElement>("button:not(:disabled)");
    (candidate ?? popoverNode).focus({ preventScroll: true });
}

async function _enterDrill(id: string): Promise<void>
{
    drillId = id;
    rovingValue = null;
    pointerMode = false;
    lastPointer = { x: Number.NaN, y: Number.NaN };
    await tick();
    if (!open || !active || drillId !== id || !popoverNode?.isConnected)
    {
        return;
    }
    const selectedOption =
        popoverNode.querySelector<HTMLButtonElement>("[role='option'][aria-selected='true']:not(:disabled)")
            ?? popoverNode.querySelector<HTMLButtonElement>("[role='option']:not(:disabled)");
    if (selectedOption)
    {
        selectedOption.focus({ preventScroll: true });
        return;
    }
    const back = popoverNode.querySelector<HTMLButtonElement>(".config-back-button:not(:disabled)");
    if (back)
    {
        back.focus({ preventScroll: true });
        return;
    }
    _focusPopoverFallback();
}

async function _exitDrill(): Promise<void>
{
    const restoreId = drillId;
    drillId = null;
    rovingValue = null;
    pointerMode = false;
    lastPointer = { x: Number.NaN, y: Number.NaN };
    await tick();
    if (!open || !active || drillId !== null || !popoverNode?.isConnected)
    {
        return;
    }
    if (restoreId)
    {
        const target = Array.from(popoverNode.querySelectorAll<HTMLButtonElement>(".config-drill-row:not(:disabled)"))
            .find(button => button.dataset.drillId === restoreId);
        if (target)
        {
            target.focus({ preventScroll: true });
            return;
        }
    }
    _focusPopoverFallback();
}

function _onPopoverPointerMove(event: PointerEvent): void
{
    if (event.clientX === lastPointer.x && event.clientY === lastPointer.y)
    {
        return;
    }
    lastPointer = { x: event.clientX, y: event.clientY };
    pointerMode = true;
}

function _onPopoverKeyDown(event: KeyboardEvent): void
{
    if (["ArrowDown", "ArrowUp", "Home", "End", "Tab"].includes(event.key))
    {
        pointerMode = false;
    }
}

function _onListboxKeyDown(event: KeyboardEvent): void
{
    if (event.metaKey || event.ctrlKey || event.altKey)
    {
        return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key))
    {
        return;
    }
    const listbox = event.currentTarget;
    if (!(listbox instanceof HTMLElement))
    {
        return;
    }
    const options = Array.from(listbox.querySelectorAll<HTMLButtonElement>("[role='option']:not(:disabled)"));
    if (options.length === 0)
    {
        return;
    }
    event.preventDefault();
    const activeIndex = options.findIndex(option => option === document.activeElement);
    let targetIndex = activeIndex >= 0 ? activeIndex : 0;
    if (event.key === "Home")
    {
        targetIndex = 0;
    }
    else if (event.key === "End")
    {
        targetIndex = options.length - 1;
    }
    else if (event.key === "ArrowDown")
    {
        targetIndex = activeIndex >= 0 ? (activeIndex + 1) % options.length : 0;
    }
    else if (event.key === "ArrowUp")
    {
        targetIndex = activeIndex >= 0 ? (activeIndex - 1 + options.length) % options.length : options.length - 1;
    }
    const target = options[targetIndex];
    if (!target)
    {
        return;
    }
    rovingValue = target.dataset.value ?? null;
    target.focus({ preventScroll: true });
    target.scrollIntoView({ block: "nearest" });
}

function _onDrillListKeyDown(event: KeyboardEvent): void
{
    if (event.metaKey || event.ctrlKey || event.altKey)
    {
        return;
    }
    const list = event.currentTarget instanceof HTMLElement
        ? event.currentTarget.closest(".config-drill-list")
        : null;
    if (!(list instanceof HTMLElement))
    {
        return;
    }
    const rows = Array.from(list.querySelectorAll<HTMLButtonElement>(".config-drill-row:not(:disabled)"));
    if (rows.length === 0)
    {
        return;
    }
    const activeIndex = rows.findIndex(row => row === document.activeElement);
    if (event.key === "ArrowRight")
    {
        const target = activeIndex >= 0 ? rows[activeIndex] : rows[0];
        const id = target?.dataset.drillId;
        if (id)
        {
            event.preventDefault();
            void _enterDrill(id);
        }
        return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key))
    {
        return;
    }
    event.preventDefault();
    let targetIndex = activeIndex >= 0 ? activeIndex : 0;
    if (event.key === "Home")
    {
        targetIndex = 0;
    }
    else if (event.key === "End")
    {
        targetIndex = rows.length - 1;
    }
    else if (event.key === "ArrowDown")
    {
        targetIndex = activeIndex >= 0 ? (activeIndex + 1) % rows.length : 0;
    }
    else if (event.key === "ArrowUp")
    {
        targetIndex = activeIndex >= 0 ? (activeIndex - 1 + rows.length) % rows.length : rows.length - 1;
    }
    const target = rows[targetIndex];
    if (target)
    {
        target.focus({ preventScroll: true });
        target.scrollIntoView({ block: "nearest" });
    }
}

const activeListControl = $derived(activeDrill ?? (!useDrillDown ? selectControls[0] ?? null : null));
const activeListGroups = $derived(activeListControl ? _groupedOptions(activeListControl) : []);
const activeListSelected = $derived(activeListControl?.selectedValue);

$effect(() =>
{
    if (activeListSelected !== undefined || open)
    {
        rovingValue = null;
    }
});

$effect.pre(() =>
{
    if (open && active && drillId !== null && activeDrill === null)
    {
        const focusWasInside = Boolean(
            popoverNode && document.activeElement && popoverNode.contains(document.activeElement)
        );
        drillId = null;
        rovingValue = null;
        if (focusWasInside)
        {
            void tick().then(() =>
            {
                if (open && active)
                {
                    _focusPopoverFallback();
                }
            });
        }
    }
});

$effect(() =>
{
    if (!open || !active)
    {
        drillId = null;
        rovingValue = null;
        pointerMode = false;
        lastPointer = { x: Number.NaN, y: Number.NaN };
    }
    if (!active)
    {
        open = false;
    }
});
</script>

{#snippet optionList(control: ConversationSelect, onPicked: (value: string) => void)}
    {const groups = $derived(control === activeListControl ? activeListGroups : _groupedOptions(control))}
    {
        const activeValue = $derived(
            control.options.find(option => option.value === rovingValue)?.value
                ?? control.options.find(option => option.value === control.selectedValue)?.value
                ?? control.options[0]?.value
        )
    }
    {#each groups as group, index (index)}
        {const headingId = $derived(group.groupLabel ? `${contentId}-${control.id}-group-${index}` : undefined)}
        <div class="select-group" role={headingId ? "group" : undefined} aria-labelledby={headingId}>
            {#if group.groupLabel}
                <div id={headingId} class="select-group-heading">{group.groupLabel}</div>
            {/if}
            {#each group.options as option (option.value)}
                {const selected = $derived(option.value === control.selectedValue)}
                {const labelText = $derived(renderText(option.title))}
                <button
                    type="button"
                    role="option"
                    aria-selected={selected}
                    tabindex={control.enabled && option.value === activeValue ? 0 : -1}
                    data-value={option.value}
                    disabled={!control.enabled}
                    class="popup-item config-option"
                    onclick={() => onPicked(option.value)}
                >
                    <span class="config-option-label" title={labelText}>{labelText}</span>
                    {#if selected}<CheckIcon size={14} strokeWidth={1.8} />{/if}
                </button>
            {/each}
        </div>
    {/each}
{/snippet}

{#snippet inlineBlock(control: ConversationSelect, showDivider: boolean)}
    {const title = $derived(renderText(control.title))}
    {#if showDivider}
        <div class="config-divider" role="separator"></div>
    {/if}
    {#if control.presentation === "scale"}
        <ScaleSlider
            label={title}
            value={control.selectedValue}
            disabled={!control.enabled}
            options={control.options.map(option => ({
                value: option.value,
                label: renderText(option.title)
            }))}
            onChange={value => onSelect(control.id, value)}
        />
    {:else if control.presentation === "segmented"}
        <div class="config-segmented-block">
            <div class="config-section-header">
                <span>{title}</span>
            </div>
            <SegmentedControl
                compact
                class="config-segmented-control"
                label={title}
                value={control.selectedValue}
                disabled={!control.enabled}
                options={control.options.map(option => ({
                    value: option.value,
                    label: renderText(option.title)
                }))}
                onChange={value => onSelect(control.id, value)}
            />
        </div>
    {:else if control.presentation === "toggle" && control.options.length === 2}
        <div class="config-toggle-row">
            <span class="config-toggle-label" title={title}>{title}</span>
            <Switch
                label={title}
                checked={control.selectedValue === control.options[1]?.value}
                disabled={!control.enabled}
                onChange={checked =>
                {
                    const target = checked ? control.options[1]?.value : control.options[0]?.value;
                    if (target && target !== control.selectedValue)
                    {
                        onSelect(control.id, target);
                    }
                }}
            />
        </div>
    {/if}
{/snippet}

{#if primary}
    <Popover.Root bind:open>
        <Popover.Trigger
            bind:ref={triggerNode}
            {...{ [motionKey]: buttonMotion }}
            class="control-button select-trigger config-trigger"
            aria-label={triggerTooltip ? `${primaryTitle}: ${triggerTooltip}` : primaryTitle}
            aria-controls={open ? contentId : undefined}
            disabled={anyDisabled}
        >
            <span class="selected-label" title={triggerTooltip}>
                <span>{primarySelected}</span>{#each secondaryBadges as badge, index (index)}<span
                        class="config-secondary-sep"
                        aria-hidden="true"
                    >·</span><span class="config-secondary-label">{badge}</span>{/each}
            </span>
            <ChevronDownIcon size={16} />
        </Popover.Trigger>
        {#if active}
            <Popover.Portal>
                <Popover.Content
                    bind:ref={popoverNode}
                    {...{ [motionKey]: popupMotion }}
                    id={contentId}
                    tabindex={-1}
                    class="popup-surface config-popover"
                    aria-label={primaryTitle}
                    side="top"
                    sideOffset={6}
                    collisionPadding={12}
                    align="start"
                    onpointermove={_onPopoverPointerMove}
                    onkeydown={_onPopoverKeyDown}
                    onEscapeKeydown={event =>
                    {
                        if (activeDrill !== null)
                        {
                            event.preventDefault();
                            void _exitDrill();
                        }
                    }}
                    onCloseAutoFocus={event =>
                    {
                        if (!triggerNode?.isConnected)
                        {
                            event.preventDefault();
                        }
                    }}
                >
                    {#if activeDrill}
                        <div class="config-panel config-subview" data-input={pointerMode ? "pointer" : "keyboard"}>
                            <div class="config-subview-header">
                                <button
                                    type="button"
                                    class="config-back-button"
                                    onclick={() =>
                                    {
                                        void _exitDrill();
                                    }}
                                >
                                    <ChevronLeftIcon size={14} strokeWidth={1.8} />
                                    <span>{renderText(activeDrill.title)}</span>
                                </button>
                            </div>
                            <ScrollArea class="config-options-scroll">
                                <div
                                    class="config-options-list"
                                    role="listbox"
                                    aria-label={renderText(activeDrill.title)}
                                    tabindex={-1}
                                    onkeydown={_onListboxKeyDown}
                                >
                                    {@render optionList(activeDrill, value =>
                                    {
                                        _pickOption(activeDrill, value);
                                        void _exitDrill();
                                    })}
                                </div>
                            </ScrollArea>
                        </div>
                    {:else}
                        <div class="config-panel" data-input={pointerMode ? "pointer" : "keyboard"}>
                            {#if !useDrillDown && selectControls[0]}
                                {const single = $derived(selectControls[0])}
                                <ScrollArea class="config-options-scroll">
                                    <div
                                        class="config-options-list"
                                        role="listbox"
                                        aria-label={renderText(single.title)}
                                        tabindex={-1}
                                        onkeydown={_onListboxKeyDown}
                                    >
                                        {@render optionList(single, value => _pickOption(single, value))}
                                    </div>
                                </ScrollArea>
                            {:else if useDrillDown}
                                <div class="config-drill-list">
                                    {#each selectControls as select (select.id)}
                                        {const rowTitle = $derived(renderText(select.title))}
                                        {const rowSelected = $derived(selectedControlLabel(select, renderText))}
                                        <button
                                            type="button"
                                            class="popup-item config-drill-row"
                                            data-drill-id={select.id}
                                            disabled={!select.enabled}
                                            onkeydown={_onDrillListKeyDown}
                                            onclick={() =>
                                            {
                                                void _enterDrill(select.id);
                                            }}
                                        >
                                            <span class="config-drill-title" title={rowTitle}>{rowTitle}</span>
                                            <span class="config-drill-value">
                                                <span title={rowSelected}>{rowSelected}</span>
                                                <ChevronRightIcon size={14} strokeWidth={1.8} />
                                            </span>
                                        </button>
                                    {/each}
                                </div>
                            {/if}
                            {#each inlineControls as inline, index (inline.id)}
                                {@render inlineBlock(inline, selectControls.length > 0 || index > 0)}
                            {/each}
                        </div>
                    {/if}
                </Popover.Content>
            </Popover.Portal>
        {/if}
    </Popover.Root>
{/if}

<style>
.config-secondary-sep {
  color: var(--text-tertiary);
  padding-inline: .28em;
}
.selected-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.config-secondary-label {
  color: var(--text-secondary);
}
:global(.config-popover) {
  display: flex;
  flex-direction: column;
  z-index: 20;
  width: min(19rem, calc(100vw - 24px));
  max-height: min(var(--bits-popover-content-available-height), calc(100vh - 24px));
  padding: var(--popup-padding);
  --scrollbar-size: 10px;
  font-size: var(--font-control);
  line-height: var(--control-line-height);
}
.config-panel {
  display: flex;
  flex-direction: column;
  min-height: 0;
  max-height: 100%;
  gap: .125rem;
}
.config-subview {
  animation: config-slide-in var(--motion-enter) var(--motion-ease);
}
@keyframes config-slide-in {
  from { opacity: 0; transform: translateX(8px); }
  to { opacity: 1; transform: translateX(0); }
}
:global(:root[data-ui-active="false"]) .config-subview { animation: none; }
@media (prefers-reduced-motion: reduce) { .config-subview { animation: none; } }

:global(.config-options-scroll) {
  flex: 1 1 auto;
  min-height: 0;
  max-height: 26rem;
  padding-inline-end: 0;
}
:global(.config-options-scroll:has(.scroll-thumb)) {
  padding-inline-end: calc(var(--scrollbar-size) + 2px);
}
.config-options-list {
  display: flex;
  flex-direction: column;
}
.config-option {
  width: 100%;
  border: 0;
  background: transparent;
  color: var(--text-primary);
  font-weight: 400;
  text-align: start;
  cursor: pointer;
}
.config-option-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.config-option :global(svg) {
  color: var(--accent);
  flex-shrink: 0;
}
@media (hover: hover) and (pointer: fine) {
  .config-panel[data-input="pointer"] .config-option:hover:not(:disabled),
  .config-panel[data-input="pointer"] .config-drill-row:hover:not(:disabled),
  .config-panel[data-input="pointer"] .config-back-button:hover:not(:disabled) {
    background: var(--surface-selected);
  }
  .config-panel[data-input="keyboard"]
    :is(.config-option, .config-drill-row, .config-back-button):hover:not(:disabled, [aria-disabled="true"], :focus-visible) {
    background: transparent;
  }
}
.config-panel[data-input="pointer"]
  :is(.config-option, .config-drill-row, .config-back-button):focus-visible:not(:hover) {
  background: transparent;
}
.config-panel[data-input="keyboard"]
  :is(.config-option, .config-drill-row, .config-back-button):focus-visible:not(:disabled) {
  background: var(--surface-selected);
}

.config-drill-list {
  display: flex;
  flex-direction: column;
}
.config-drill-row {
  width: 100%;
  border: 0;
  background: transparent;
  color: var(--text-primary);
  font-weight: 400;
  cursor: pointer;
}
.config-drill-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-secondary);
  font-weight: 500;
}
.config-drill-value {
  display: inline-flex;
  align-items: center;
  gap: .25rem;
  min-width: 0;
  color: var(--text-primary);
  font-weight: 500;
}
.config-drill-value > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.config-drill-value :global(svg) {
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.config-subview-header {
  display: flex;
  align-items: center;
  padding: .125rem .125rem .375rem;
  border-bottom: 1px solid var(--border-subtle);
  margin-bottom: .25rem;
}
.config-back-button {
  width: 100%;
  min-width: 0;
  justify-content: flex-start;
  min-height: 1.75rem;
  padding: .25rem .375rem;
  border: 0;
  border-radius: var(--popup-item-radius);
  background: transparent;
  color: var(--text-primary);
  font-size: var(--font-control);
  font-weight: 600;
  gap: .375rem;
  cursor: pointer;
}
.config-back-button span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.config-divider {
  height: 1px;
  margin: .375rem .375rem .25rem;
  background: var(--border-subtle);
}
.config-segmented-block {
  display: flex;
  flex-direction: column;
  gap: .5rem;
  padding: .35rem .375rem .25rem;
}
.config-section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 1.125rem;
  color: var(--text-secondary);
  font-size: var(--font-control);
  line-height: 1.125rem;
  font-weight: 500;
}
:global(.config-segmented-control) {
  width: 100%;
  height: 30px;
}
:global(.config-segmented-control .segmented-item) {
  flex: 1 1 0;
  justify-content: center;
}
.config-toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  padding: .125rem .375rem;
}
.config-toggle-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-secondary);
  font-size: var(--font-control);
  font-weight: 500;
}
</style>
