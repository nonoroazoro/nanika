<script lang="ts">
import { styleMotion } from "../motion/style";
import { createAttachmentKey } from "svelte/attachments";
import { onDestroy, untrack } from "svelte";
import { uiActivity } from "../../ui/activity";
import { setScrollMetricRegistry } from "./scroll-metric";

import type { Snippet } from "svelte";
import type { HTMLAttributes } from "svelte/elements";
import type { ScrollMetricProvider } from "./ScrollMetricProvider";

const MIN_THUMB_HEIGHT = 18;
const motionKey = createAttachmentKey();
const scrollbarMotion = styleMotion({
    properties: ["opacity"],
    scope: ".scroll-area",
    ease: "linear",
    duration: element => (element.closest("[data-revealed]") ? "--motion-scrollbar-show" : "--motion-scrollbar-hide")
});

interface Props extends HTMLAttributes<HTMLDivElement>
{
    children: Snippet;
    class?: string;
    style?: string;
    onscroll?: (event: UIEvent & { currentTarget: EventTarget & HTMLDivElement; }) => void;
    ondragend?: () => void;
    viewport?: HTMLDivElement | null;
    viewportClass?: string;
    viewportProps?: HTMLAttributes<HTMLDivElement>;
}

let {
    viewport = $bindable(null),
    viewportClass = "",
    viewportProps = {},
    children,
    class: className,
    onscroll,
    ondragend,
    onpointerenter,
    onpointerleave,
    ...attributes
}: Props = $props();

let area = $state<HTMLDivElement | null>(null);
let content = $state<HTMLDivElement | null>(null);
let track = $state<HTMLDivElement | null>(null);
let thumb = $state<HTMLDivElement | null>(null);
let hovered = $state(false);
let scrolling = $state(false);
let dragging = $state(false);
let hasOverflow = $state(false);
let thumbHeight = $state(0);
let thumbTop = 0;
let dragGrabOffset = 0;
let dragPointerId: number | null = null;
let dragPointerType = "";
let lastDragClientY = Number.NaN;
let cleanupDragListeners: (() => void) | null = null;
let savedUserSelect: { standard: string; webkit: string; } | null = null;
let hideTimer: ReturnType<typeof setTimeout> | undefined;
let metricProvider: ScrollMetricProvider | null = null;
const revealed = $derived($uiActivity.visible && hasOverflow && (hovered || scrolling || dragging));

setScrollMetricRegistry({
    register(provider: ScrollMetricProvider): () => void
    {
        metricProvider = provider;
        _syncThumb();
        return () =>
        {
            if (metricProvider === provider)
            {
                metricProvider = null;
                _syncThumb();
            }
        };
    },
    notify(): void
    {
        _syncThumb();
    }
});

// Hidden documents end visual activity immediately, including an interrupted fade.
$effect(() =>
{
    if (!$uiActivity.visible)
    {
        hovered = false;
        _endDrag();
        _stopReveal();
    }
});

$effect(() =>
{
    const owner = viewport;
    const inner = content;
    const rail = track;
    if (!owner || !rail)
    {
        return;
    }
    const observer = new ResizeObserver(entries =>
    {
        // When a virtual list supplies an immutable scroll metric, it notifies synchronously
        // after measuring and anchoring; ignore pre-measurement ancestor content resizes.
        if (metricProvider && entries.every(entry => entry.target === inner))
        {
            return;
        }
        _syncThumb();
    });
    observer.observe(owner);
    observer.observe(rail);
    if (inner)
    {
        observer.observe(inner);
    }
    _syncThumb();
    return () => observer.disconnect();
});

$effect(() =>
{
    if (thumb && hasOverflow)
    {
        thumb.style.transform = `translate3d(0, ${thumbTop}px, 0)`;
    }
});

onDestroy(() =>
{
    _endDrag();
    _stopReveal();
});

function _trackMetrics(rail: HTMLDivElement): { paddingStart: number; usable: number; }
{
    const style = getComputedStyle(rail);
    const paddingStart = Number.parseFloat(style.paddingTop) || 0;
    const paddingEnd = Number.parseFloat(style.paddingBottom) || 0;
    return {
        paddingStart,
        usable: Math.max(0, rail.clientHeight - paddingStart - paddingEnd)
    };
}

function _syncThumb(): void
{
    // Read viewport, track, and thumb imperatively so ResizeObserver and ScrollMetricRegistry callers never subscribe to thumb mount toggles.
    untrack(() =>
    {
        const owner = viewport;
        const rail = track;
        if (!owner || !rail)
        {
            return;
        }
        const { usable: trackHeight } = _trackMetrics(rail);
        if (trackHeight <= 0)
        {
            hasOverflow = false;
            return;
        }
        const metric = metricProvider?.read() ?? null;
        if (metric)
        {
            if (!metric.overflow)
            {
                hasOverflow = false;
                return;
            }
            hasOverflow = true;
            const effectiveTotal = Math.max(metric.total, metric.viewport + 1);
            const nextHeight = Math.min(
                trackHeight,
                Math.max(MIN_THUMB_HEIGHT, trackHeight * (metric.viewport / effectiveTotal))
            );
            const denominator = metric.top + Math.max(0, metric.total - metric.bottom);
            const progress = denominator > 0 ? Math.max(0, Math.min(1, metric.top / denominator)) : 0;
            thumbHeight = nextHeight;
            thumbTop = progress * Math.max(0, trackHeight - nextHeight);
            if (thumb)
            {
                thumb.style.transform = `translate3d(0, ${thumbTop}px, 0)`;
            }
            return;
        }
        const scrollHeight = owner.scrollHeight;
        const clientHeight = owner.clientHeight;
        if (scrollHeight <= clientHeight + 1)
        {
            hasOverflow = false;
            return;
        }
        hasOverflow = true;
        const nextHeight = Math.min(
            trackHeight,
            Math.max(MIN_THUMB_HEIGHT, trackHeight * (clientHeight / scrollHeight))
        );
        const maxScroll = Math.max(1, scrollHeight - clientHeight);
        const progress = Math.max(0, Math.min(1, owner.scrollTop / maxScroll));
        thumbHeight = nextHeight;
        thumbTop = progress * Math.max(0, trackHeight - nextHeight);
        if (thumb)
        {
            thumb.style.transform = `translate3d(0, ${thumbTop}px, 0)`;
        }
    });
}

function _applyDrag(pointerY: number, trackHeight: number): void
{
    const owner = viewport;
    if (!owner || !hasOverflow)
    {
        return;
    }
    const travel = Math.max(1, trackHeight - thumbHeight);
    const progress = Math.max(0, Math.min(1, (pointerY - dragGrabOffset) / travel));
    const maxScroll = Math.max(0, owner.scrollHeight - owner.clientHeight);
    if (progress <= 0)
    {
        owner.scrollTop = 0;
    }
    else if (progress >= 1)
    {
        owner.scrollTop = maxScroll;
    }
    else if (metricProvider)
    {
        const metric = metricProvider.read();
        if (metric)
        {
            const span = Math.max(0, Math.min(metric.total, metric.bottom - metric.top));
            const targetMetric = progress * Math.max(0, metric.total - span);
            owner.scrollTop = metricProvider.scrollTopFor(targetMetric);
        }
        else
        {
            owner.scrollTop = progress * maxScroll;
        }
    }
    else
    {
        owner.scrollTop = progress * maxScroll;
    }
    _syncThumb();
}

function _stopReveal(): void
{
    clearTimeout(hideTimer);
    hideTimer = undefined;
    scrolling = false;
}

function _scroll(event: UIEvent & { currentTarget: EventTarget & HTMLDivElement; }): void
{
    _syncThumb();
    viewportProps.onscroll?.(event);
    onscroll?.(event);
    if (!$uiActivity.visible)
    {
        return;
    }
    scrolling = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(_stopReveal, 500);
}

function _leave(event: PointerEvent & { currentTarget: EventTarget & HTMLDivElement; }): void
{
    onpointerleave?.(event);
    hovered = false;
    _stopReveal();
}

function _suspendUserSelect(): void
{
    if (savedUserSelect || typeof document === "undefined")
    {
        return;
    }
    // Pointer capture does not prevent text selection in WebKit while dragging the thumb.
    savedUserSelect = {
        standard: document.body.style.userSelect,
        webkit: document.body.style.webkitUserSelect
    };
    document.body.style.userSelect = "none";
    document.body.style.webkitUserSelect = "none";
}

function _restoreUserSelect(): void
{
    if (!savedUserSelect || typeof document === "undefined")
    {
        return;
    }
    document.body.style.userSelect = savedUserSelect.standard;
    document.body.style.webkitUserSelect = savedUserSelect.webkit;
    savedUserSelect = null;
}

function _preventEvent(event: Event): void
{
    event.preventDefault();
}

function _dragToClientY(clientY: number): void
{
    if (!dragging || !track || clientY === lastDragClientY)
    {
        return;
    }
    lastDragClientY = clientY;
    const rect = track.getBoundingClientRect();
    const { paddingStart, usable } = _trackMetrics(track);
    _applyDrag(clientY - rect.top - paddingStart, usable);
}

function _windowPointerMove(event: PointerEvent): void
{
    if (!dragging)
    {
        return;
    }
    if (dragPointerType !== "mouse" && event.pointerId !== dragPointerId)
    {
        return;
    }
    _dragToClientY(event.clientY);
}

function _windowMouseMove(event: MouseEvent): void
{
    if (!dragging || dragPointerType !== "mouse")
    {
        return;
    }
    _dragToClientY(event.clientY);
}

function _windowPointerUp(event: PointerEvent): void
{
    if (dragPointerType === "mouse" || event.pointerId === dragPointerId)
    {
        _endDrag();
    }
}

function _windowMouseUp(event: MouseEvent): void
{
    if (dragPointerType === "mouse" && event.button === 0)
    {
        _endDrag();
    }
}

function _windowPointerCancel(event: PointerEvent): void
{
    if (event.pointerId === dragPointerId)
    {
        _endDrag();
    }
}

function _endDrag(): void
{
    cleanupDragListeners?.();
    cleanupDragListeners = null;
    dragPointerId = null;
    dragPointerType = "";
    lastDragClientY = Number.NaN;
    _restoreUserSelect();
    if (!dragging)
    {
        return;
    }
    dragging = false;
    if (area?.matches(":hover"))
    {
        hovered = true;
    }
    _stopReveal();
    ondragend?.();
}

function _attachDragListeners(pointerType: string): void
{
    if (typeof window === "undefined")
    {
        return;
    }
    // Own drag continuity on window without setPointerCapture or buttons===0 aborts,
    // avoiding WKWebView capture drops and zero-buttons mouse/trackpad moves.
    window.addEventListener("pointermove", _windowPointerMove, { capture: true });
    window.addEventListener("pointerup", _windowPointerUp, { capture: true });
    window.addEventListener("blur", _endDrag);
    window.addEventListener("dragstart", _preventEvent, { capture: true });
    window.addEventListener("selectstart", _preventEvent, { capture: true });
    if (pointerType === "mouse")
    {
        window.addEventListener("mousemove", _windowMouseMove, { capture: true });
        window.addEventListener("mouseup", _windowMouseUp, { capture: true });
    }
    else
    {
        window.addEventListener("pointercancel", _windowPointerCancel, { capture: true });
    }
    cleanupDragListeners = () =>
    {
        window.removeEventListener("pointermove", _windowPointerMove, { capture: true });
        window.removeEventListener("pointerup", _windowPointerUp, { capture: true });
        window.removeEventListener("blur", _endDrag);
        window.removeEventListener("dragstart", _preventEvent, { capture: true });
        window.removeEventListener("selectstart", _preventEvent, { capture: true });
        if (pointerType === "mouse")
        {
            window.removeEventListener("mousemove", _windowMouseMove, { capture: true });
            window.removeEventListener("mouseup", _windowMouseUp, { capture: true });
        }
        else
        {
            window.removeEventListener("pointercancel", _windowPointerCancel, { capture: true });
        }
    };
}

function _trackPointerDown(event: PointerEvent): void
{
    if (event.button !== 0 || !viewport || !track || !hasOverflow)
    {
        return;
    }
    _endDrag();
    _suspendUserSelect();
    dragging = true;
    dragPointerId = event.pointerId;
    dragPointerType = event.pointerType;
    lastDragClientY = event.clientY;
    _attachDragListeners(event.pointerType);
    const rect = track.getBoundingClientRect();
    const { paddingStart, usable } = _trackMetrics(track);
    const pointerY = event.clientY - rect.top - paddingStart;
    if (pointerY >= thumbTop && pointerY <= thumbTop + thumbHeight)
    {
        dragGrabOffset = pointerY - thumbTop;
    }
    else
    {
        dragGrabOffset = thumbHeight / 2;
        _applyDrag(pointerY, usable);
    }
}

function _trackWheel(event: WheelEvent): void
{
    const owner = viewport;
    if (!owner)
    {
        return;
    }
    const maxScroll = Math.max(0, owner.scrollHeight - owner.clientHeight);
    if (maxScroll <= 0)
    {
        return;
    }
    const next = owner.scrollTop + event.deltaY;
    owner.scrollTop = Math.max(0, Math.min(maxScroll, next));
    if (next > 0 && next < maxScroll)
    {
        event.preventDefault();
    }
}
</script>

<div
    {...attributes}
    bind:this={area}
    class={["scroll-area", className]}
    data-revealed={revealed ? "" : undefined}
    data-dragging={dragging ? "" : undefined}
    onpointerenter={event =>
    {
        onpointerenter?.(event);
        hovered = true;
    }}
    onpointerleave={_leave}
>
    <div
        {...viewportProps}
        bind:this={viewport}
        data-scroll-area-viewport=""
        class={["scroll-viewport", viewportClass, viewportProps.class]}
        onscroll={_scroll}
    >
        <div bind:this={content} class="scroll-content">
            {@render children()}
        </div>
    </div>
    <div
        bind:this={track}
        class="scroll-track"
        data-orientation="vertical"
        {...{ [motionKey]: scrollbarMotion }}
        onmousedown={_preventEvent}
        onpointerdown={_trackPointerDown}
        onwheel={_trackWheel}
    >
        {#if hasOverflow}
            <div
                bind:this={thumb}
                class="scroll-thumb"
                style:height={`${thumbHeight}px`}
            >
            </div>
        {/if}
    </div>
</div>

<style>
/* Keep a separate rail even while its thumb is hidden, so selection surfaces
   never paint beneath it and overflow changes cannot shift the content. */
:where(.scroll-area) { position: relative; display: flex; flex: 1; flex-direction: column; min-width: 0; min-height: 0; padding-inline-end: calc(var(--scrollbar-size) + var(--space-1)); overflow: hidden; }
:where(.scroll-viewport) { display: flex; flex-direction: column; align-items: stretch; width: 100%; min-height: 0; max-height: inherit; flex: 1; overflow-y: auto; overflow-x: hidden; scrollbar-width: none; -ms-overflow-style: none; }
.scroll-viewport::-webkit-scrollbar { display: none; }
.scroll-content { display: flex; flex-direction: column; flex: 1 0 auto; width: 100%; min-width: 0; }
.scroll-track {
  position: absolute;
  top: 0;
  inset-inline-end: 0;
  bottom: 0;
  box-sizing: border-box;
  width: var(--scrollbar-size);
  padding: 4px 0;
  opacity: 0;
  pointer-events: none;
  touch-action: none;
  user-select: none;
}
.scroll-area[data-revealed] > .scroll-track {
  opacity: 1;
  pointer-events: auto;
}
/* Thumb owns vertical position and the full symmetric hit box inside the track;
   its centered ::before paints the slim resting pill and expands calmly on track
   hover/drag with brief enter/leave hysteresis so fast pass-throughs never flicker. */
.scroll-thumb { position: relative; width: 100%; }
.scroll-thumb::before {
  content: "";
  position: absolute;
  inset-block: 0;
  inset-inline: 0;
  margin-inline: auto;
  width: 6px;
  border-radius: 999px;
  background: var(--scrollbar-thumb);
  transition-property: width, background-color;
  transition-duration: var(--motion-scrollbar-collapse);
  transition-timing-function: var(--motion-menu-settle-ease);
  transition-delay: var(--motion-scrollbar-collapse-delay);
}
@media (hover: hover) and (pointer: fine) {
  .scroll-track:hover > .scroll-thumb::before {
    width: 10px;
    background: var(--scrollbar-thumb-hover);
    transition-duration: var(--motion-scrollbar-expand);
    transition-delay: var(--motion-scrollbar-expand-delay);
  }
}
.scroll-area[data-dragging] > .scroll-track > .scroll-thumb::before {
  width: 10px;
  background: var(--scrollbar-thumb-active);
  transition-duration: var(--motion-switch);
  transition-delay: 0ms;
}
:global(:root[data-ui-active="false"]) .scroll-thumb::before { transition-property: none; }
@media (prefers-reduced-motion: reduce) { .scroll-thumb::before { transition-property: none; } }
</style>
