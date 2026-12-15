<script lang="ts">
import { onDestroy } from "svelte";
import {
    scaleFillClipPath,
    scaleIndexFromClientX,
    scaleKeyboardNextIndex,
    scaleStepOffset,
    scaleStepRatio,
    scaleThumbTransform
} from "./scale-slider";

interface ScaleOption
{
    value: string;
    label: string;
}

const {
    label,
    value,
    options,
    disabled = false,
    onChange
}: {
    label: string;
    value: string;
    options: readonly ScaleOption[];
    disabled?: boolean;
    onChange: (value: string) => void;
} = $props();

let trackNode = $state<HTMLDivElement | null>(null);
let dragging = $state(false);
let previewIndex = $state<number | null>(null);
let pendingCommit = $state<{ target: string; from: string; } | null>(null);
let activePointerId: number | null = null;
let dragTrackRect: { left: number; width: number; } | null = null;
let cleanupDragListeners: (() => void) | null = null;

onDestroy(() => _resetDrag());

const committedIndex = $derived.by(() =>
{
    const found = options.findIndex(option => option.value === value);
    return found >= 0 ? found : 0;
});
const pendingIndex = $derived.by(() =>
{
    if (!pendingCommit)
    {
        return -1;
    }
    const target = pendingCommit.target;
    return options.findIndex(option => option.value === target);
});
const activeIndex = $derived.by(() =>
{
    if (previewIndex !== null)
    {
        return previewIndex;
    }
    return pendingIndex >= 0 ? pendingIndex : committedIndex;
});
const activeOption = $derived(options[activeIndex] ?? options[0]);
const stepCount = $derived(options.length);
const activeRatio = $derived(scaleStepRatio(activeIndex, stepCount));

$effect(() =>
{
    if (disabled || stepCount === 0)
    {
        _resetDrag();
        pendingCommit = null;
        return;
    }
    if (previewIndex !== null && previewIndex >= stepCount)
    {
        previewIndex = stepCount - 1;
    }
});

$effect(() =>
{
    if (disabled || stepCount === 0 || !pendingCommit)
    {
        return;
    }
    if (value === pendingCommit.target || !options.some(option => option.value === pendingCommit?.target))
    {
        pendingCommit = null;
        return;
    }
    const timer = setTimeout(() =>
    {
        pendingCommit = null;
    }, 1200);
    return () => clearTimeout(timer);
});

function _indexFromClientX(clientX: number): number
{
    const rect = dragTrackRect ?? trackNode?.getBoundingClientRect();
    if (!rect)
    {
        return 0;
    }
    return scaleIndexFromClientX(clientX, rect.left, rect.width, stepCount);
}

function _commitIndex(index: number): void
{
    const target = options[index];
    const current = pendingCommit?.target ?? value;
    if (disabled || !target || target.value === current)
    {
        return;
    }
    pendingCommit = target.value === value ? null : { target: target.value, from: value };
    onChange(target.value);
}

function _resetDrag(): void
{
    cleanupDragListeners?.();
    cleanupDragListeners = null;
    dragging = false;
    previewIndex = null;
    activePointerId = null;
    dragTrackRect = null;
}

function _attachDragListeners(): void
{
    if (typeof window === "undefined")
    {
        return;
    }
    const onBlur = (): void => _resetDrag();
    window.addEventListener("pointermove", _onPointerMove, { capture: true });
    window.addEventListener("pointerup", _onPointerUp, { capture: true });
    window.addEventListener("pointercancel", _onPointerCancel, { capture: true });
    window.addEventListener("blur", onBlur);
    cleanupDragListeners = () =>
    {
        window.removeEventListener("pointermove", _onPointerMove, { capture: true });
        window.removeEventListener("pointerup", _onPointerUp, { capture: true });
        window.removeEventListener("pointercancel", _onPointerCancel, { capture: true });
        window.removeEventListener("blur", onBlur);
    };
}

function _onPointerDown(event: PointerEvent): void
{
    if (disabled || stepCount === 0 || dragging || (event.pointerType === "mouse" && event.button !== 0))
    {
        return;
    }
    event.preventDefault();
    trackNode?.focus({ preventScroll: true });
    if (trackNode)
    {
        const rect = trackNode.getBoundingClientRect();
        dragTrackRect = { left: rect.left, width: rect.width };
    }
    activePointerId = event.pointerId;
    dragging = true;
    previewIndex = _indexFromClientX(event.clientX);
    _attachDragListeners();
}

function _onPointerMove(event: PointerEvent): void
{
    if (!dragging || event.pointerId !== activePointerId)
    {
        return;
    }
    const next = _indexFromClientX(event.clientX);
    if (next !== previewIndex)
    {
        previewIndex = next;
    }
}

function _onPointerUp(event: PointerEvent): void
{
    if (!dragging || event.pointerId !== activePointerId)
    {
        return;
    }
    const next = _indexFromClientX(event.clientX);
    _commitIndex(next);
    _resetDrag();
}

function _onPointerCancel(event: PointerEvent): void
{
    if (activePointerId !== null && event.pointerId !== activePointerId)
    {
        return;
    }
    _resetDrag();
}

function _onKeyDown(event: KeyboardEvent): void
{
    if (disabled || event.metaKey || event.ctrlKey || event.altKey || event.isComposing)
    {
        return;
    }
    const next = scaleKeyboardNextIndex(activeIndex, event.key, stepCount);
    if (next !== null)
    {
        event.preventDefault();
        _resetDrag();
        _commitIndex(next);
    }
}
</script>

<div class="scale-slider" class:disabled class:dragging>
    <div class="scale-header">
        <span class="scale-title" title={label}>{label}</span>
        <span class="scale-value" title={activeOption?.label ?? value}>{activeOption?.label ?? value}</span>
    </div>
    <div
        bind:this={trackNode}
        class="scale-track"
        role="slider"
        tabindex={disabled ? -1 : 0}
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={Math.max(0, stepCount - 1)}
        aria-valuenow={activeIndex}
        aria-valuetext={activeOption?.label ?? value}
        aria-disabled={disabled || undefined}
        onpointerdown={_onPointerDown}
        onpointermove={_onPointerMove}
        onpointerup={_onPointerUp}
        onpointercancel={_onPointerCancel}
        onkeydown={_onKeyDown}
    >
        <div
            class="scale-fill"
            style={`clip-path: ${scaleFillClipPath(activeRatio, stepCount)};`}
            aria-hidden="true"
        >
        </div>
        <div class="scale-dots" aria-hidden="true">
            {#each options as option, index (option.value)}
                {@const ratio = scaleStepRatio(index, stepCount)}
                <span
                    class="scale-dot"
                    class:filled={index <= activeIndex}
                    class:active={index === activeIndex}
                    style={`left: ${scaleStepOffset(ratio)};`}
                ></span>
            {/each}
        </div>
        <div class="scale-thumb-rail" aria-hidden="true">
            <div
                class="scale-thumb-carrier"
                style={`transform: ${scaleThumbTransform(activeRatio)};`}
            >
                <span class="scale-thumb"></span>
            </div>
        </div>
    </div>
</div>

<style>
.scale-slider {
  display: flex;
  flex-direction: column;
  gap: .5rem;
  min-width: 0;
  padding: .35rem .375rem .25rem;
  overflow: clip;
}
.scale-slider.disabled {
  opacity: .5;
}
.scale-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  height: 1.125rem;
  font-size: var(--font-control);
  line-height: 1.125rem;
}
.scale-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-secondary);
  font-weight: 500;
}
.scale-value {
  flex-shrink: 0;
  max-width: 50%;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-primary);
  font-weight: 600;
}
.scale-track {
  position: relative;
  height: 30px;
  border-radius: 999px;
  background: var(--segmented-surface);
  box-shadow: inset 0 0 0 1px var(--segmented-border);
  cursor: pointer;
  touch-action: none;
  user-select: none;
  -webkit-user-select: none;
}
.scale-slider.disabled .scale-track {
  cursor: default;
}
.scale-track:focus-visible {
  box-shadow: inset 0 0 0 1px var(--accent), 0 0 0 2px color-mix(in srgb, var(--accent) 24%, transparent);
}
.scale-fill {
  position: absolute;
  inset: 0;
  border-radius: 999px;
  background: var(--switch-active);
  transition:
    clip-path var(--motion-switch) var(--motion-ease),
    background-color var(--motion-control) var(--motion-ease);
}
.scale-dots {
  position: absolute;
  inset: 0;
  pointer-events: none;
}
.scale-dot {
  position: absolute;
  top: 50%;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  transform: translate(-50%, -50%);
  background: color-mix(in srgb, var(--text-tertiary) 62%, transparent);
  transition:
    opacity var(--motion-enter) var(--motion-ease),
    background-color var(--motion-enter) var(--motion-ease);
}
.scale-dot.filled {
  background: rgb(255 255 255 / 55%);
}
.scale-dot.active {
  opacity: 0;
}
.scale-thumb-rail {
  position: absolute;
  inset: 3px;
  pointer-events: none;
}
.scale-thumb-carrier {
  position: absolute;
  inset-block: 0;
  left: 0;
  width: calc(100% - 24px);
  pointer-events: none;
  transition: transform var(--motion-switch) var(--motion-ease);
}
.scale-thumb {
  position: absolute;
  left: 0;
  top: 0;
  width: 24px;
  height: 24px;
  border-radius: 50%;
  background: #ffffff;
  border: 1px solid rgb(15 23 42 / 8%);
  box-shadow: 0 1px 3px rgb(0 0 0 / 18%), 0 1px 1px rgb(0 0 0 / 8%);
  pointer-events: none;
  transform: scale(1);
  transform-origin: center;
  transition: transform var(--motion-enter) var(--motion-ease);
}
.scale-slider.dragging .scale-thumb {
  transform: scale(1.06);
}
:global(:root[data-ui-active="false"]) .scale-fill,
:global(:root[data-ui-active="false"]) .scale-dot,
:global(:root[data-ui-active="false"]) .scale-thumb-carrier,
:global(:root[data-ui-active="false"]) .scale-thumb {
  transition: none;
}
:global(:root[data-ui-active="false"]) .scale-slider.dragging .scale-thumb {
  transform: scale(1);
}
@media (prefers-reduced-motion: reduce) {
  .scale-fill, .scale-dot, .scale-thumb-carrier, .scale-thumb {
    transition: none;
  }
  .scale-slider.dragging .scale-thumb {
    transform: scale(1);
  }
}
</style>
