<script lang="ts" generics="Item">
import { flushSync, onDestroy, untrack } from "svelte";
import { Spring } from "svelte/motion";
import { motionAvailability } from "../motion/policy";
import { getScrollMetricRegistry } from "../ui/scroll-metric";
import type { Snippet } from "svelte";
import type { TransitionConfig } from "svelte/transition";
import type { ScrollMetric } from "../ui/ScrollMetric";
import type { VirtualCollection } from "./VirtualCollection";
import { VirtualLayout } from "./VirtualLayout";
const {
    collection,
    itemKey,
    estimate,
    viewport,
    following = false,
    smoothFollow = false,
    anchorMeasurements = true,
    ownsScrollMetric = false,
    overscan = 800,
    children,
    onRange,
    onVersion,
    rowMotion
}: {
    collection: VirtualCollection<Item>;
    itemKey: (item: Item) => string;
    estimate: (item: Item) => number;
    viewport: HTMLElement | null;
    following?: boolean;
    smoothFollow?: boolean;
    anchorMeasurements?: boolean;
    ownsScrollMetric?: boolean;
    overscan?: number;
    children: Snippet<[Item, number]>;
    onRange?: (items: Item[]) => void;
    onVersion?: () => void;
    rowMotion?: (element: HTMLElement, item: Item) => TransitionConfig;
} = $props();
const metricRegistry = getScrollMetricRegistry();
const motion = motionAvailability();
// Retarget one continuous spring as output grows. Observers never start competing scrolls.
const followPosition = new Spring(0, { stiffness: .15, damping: .85, precision: .1 });
let followReady = false;
$effect(() =>
{
    const enabled = following && smoothFollow && $motion;
    if (!enabled)
    {
        untrack(() =>
        {
            followReady = false;
            void followPosition.set(viewport?.scrollTop ?? 0, { instant: true });
            if (following)
            {
                _follow();
            }
        });
    }
});
$effect(() =>
{
    const position = followPosition.current;
    if (following && smoothFollow && viewport && followReady)
    {
        const target = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
        const next = Math.min(target, position);
        // Native clamping/anchoring can advance the viewport before the spring ticks.
        // Growing output must never pull that position backward or cancel elastic overscroll.
        if (next > viewport.scrollTop)
        {
            viewport.scrollTop = next;
        }
    }
});
onDestroy(() =>
{
    void followPosition.set(followPosition.current, { instant: true });
});
let root = $state<HTMLDivElement>();
$effect(() =>
{
    if (!$motion && root)
    {
        for (const animation of root.getAnimations({ subtree: true }))
        {
            const target = (animation.effect as KeyframeEffect | null)?.target;
            if (target instanceof HTMLElement && target.classList.contains("virtual-row"))
            {
                animation.finish();
            }
        }
    }
});
const layout = new VirtualLayout();
// Only structural source edits animate. Recycling a row while scrolling must remain immediate.
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Transition bookkeeping must not invalidate rendering effects.
const transitioning = new Set<string>();
let start = $state(0);
let end = $state(0);
let before = $state(0);
let after = $state(0);
let observer: ResizeObserver | undefined;
let frame = 0;
let layoutVersion = $state(0);
const visible = $derived.by(() =>
{
    if (layoutVersion < 0)
    {
        return [];
    }
    return collection.slice(start, end);
});
const renderedRows = $derived(visible.map((item, index) => ({
    item,
    key: itemKey(item),
    height: layout.height(itemKey(item)),
    index: start + index
})));
onDestroy(() => onRange?.([]));
$effect(() =>
{
    const source = collection;
    return untrack(() =>
        source.subscribe((index, removed, items, reset) =>
        {
            const measured = items.map(item => ({ key: itemKey(item), height: estimate(item) }));
            const inserted = measured.filter(row => layout.index(row.key) < 0);
            if (reset)
            {
                transitioning.clear();
                followReady = false;
            }
            else if (rowMotion)
            {
                const retained = new Set(measured.map(row => row.key));
                for (const row of renderedRows)
                {
                    if (row.index >= index && row.index < index + removed && !retained.has(row.key))
                    {
                        transitioning.add(row.key);
                    }
                }
            }
            if (reset)
            {
                layout.reset(measured);
            }
            else
            {
                layout.splice(index, removed, measured);
            }
            layoutVersion++;
            _update();
            if (ownsScrollMetric)
            {
                metricRegistry?.notify();
            }
            if (!reset && rowMotion)
            {
                for (const row of inserted)
                {
                    const position = layout.index(row.key);
                    if (position >= start && position < end)
                    {
                        transitioning.add(row.key);
                    }
                }
            }
        })
    );
});
$effect(() =>
{
    const current = visible;
    untrack(() =>
    {
        onRange?.(current);
        onVersion?.();
    });
});
$effect(() =>
{
    // Reading spacer and measurement revisions schedules anchoring after their DOM commit.
    const committedHeight = before + after + renderedRows.reduce((height, row) => height + row.height, 0);
    const owner = viewport;
    if (following && owner && root && committedHeight >= 0)
    {
        untrack(_follow);
    }
});
$effect(() =>
{
    if (!ownsScrollMetric || !metricRegistry || !viewport || !root)
    {
        return;
    }
    return metricRegistry.register({
        read: _readScrollMetric,
        scrollTopFor: _scrollTopForMetric
    });
});
$effect(() =>
{
    const owner = viewport;
    const element = root;
    if (!owner || !element)
    {
        return;
    }
    let measurementPending = false;
    let followPending = false;
    let contentFrame = 0;
    const scheduleUpdate = (follow: boolean) =>
    {
        followPending = followPending || follow;
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(() =>
        {
            const shouldFollow = followPending;
            followPending = false;
            // Flush spacer geometry before this frame paints.
            flushSync(() =>
            {
                if (measurementPending)
                {
                    layoutVersion++;
                }
                measurementPending = false;
                _update();
            });
            if (shouldFollow && following)
            {
                untrack(_follow);
            }
            if (ownsScrollMetric)
            {
                metricRegistry?.notify();
            }
        });
    };
    const measureRow = (rowContent: HTMLElement): boolean =>
    {
        if (rowContent.querySelector('[data-source-loading="true"]'))
        {
            return false;
        }
        const key = rowContent.dataset.measureKey;
        if (!key || transitioning.has(key))
        {
            return false;
        }
        const height = rowContent.getBoundingClientRect().height;
        const delta = layout.measure(key, height);
        return delta !== 0;
    };
    const onScroll = () => scheduleUpdate(false);
    owner.addEventListener("scroll", onScroll, { passive: true });
    const resize = new ResizeObserver(() => scheduleUpdate(true));
    resize.observe(owner);
    if (ownsScrollMetric && owner.firstElementChild)
    {
        // Trailing clearance and sibling rows outside the virtual list resize the scroll content
        // without changing viewport.clientHeight; follow bottom and refresh the scroll metric here.
        resize.observe(owner.firstElementChild, { box: "border-box" });
    }
    // Worker results and async loading gates can settle without a container resize.
    // Batch into the next animation frame so streaming commits never thrash layout synchronously.
    const contentChanges = new MutationObserver(records =>
    {
        const completedLoading = records.some(record =>
            record.type === "attributes" && record.attributeName === "data-source-loading"
        );
        cancelAnimationFrame(contentFrame);
        contentFrame = requestAnimationFrame(() =>
        {
            if (completedLoading)
            {
                let changed = false;
                for (const rowElement of element.children)
                {
                    const rowContent = rowElement.firstElementChild;
                    if (rowContent instanceof HTMLElement && measureRow(rowContent))
                    {
                        changed = true;
                    }
                }
                if (changed)
                {
                    measurementPending = true;
                    scheduleUpdate(true);
                }
            }
            if (following)
            {
                untrack(_follow);
            }
        });
    });
    contentChanges.observe(element, {
        childList: true,
        characterData: true,
        attributes: true,
        attributeFilter: ["data-source-loading"],
        subtree: true
    });
    observer = new ResizeObserver(entries =>
    {
        const top = _top();
        const anchor = layout.at(top);
        let immediateCompensation = 0;
        for (const entry of entries)
        {
            const rowContent = entry.target as HTMLElement;
            if (rowContent.querySelector('[data-source-loading="true"]'))
            {
                continue;
            }
            const key = rowContent.dataset.measureKey!;
            if (transitioning.has(key))
            {
                continue;
            }
            const height = entry.borderBoxSize[0]?.blockSize ?? entry.target.getBoundingClientRect().height;
            const index = layout.index(key);
            const delta = layout.measure(key, height);
            measurementPending = measurementPending || delta !== 0;
            if (index < anchor)
            {
                immediateCompensation += delta;
            }
        }
        // Apply above-anchor scroll compensation before paint so both visible messages
        // and the immutable scroll metric stay locked on the exact same frame.
        if (following)
        {
            untrack(_follow);
        }
        else if (anchorMeasurements && immediateCompensation !== 0)
        {
            owner.scrollTop += immediateCompensation;
        }
        if (measurementPending)
        {
            if (ownsScrollMetric)
            {
                metricRegistry?.notify();
            }
            scheduleUpdate(true);
        }
    });
    for (const rowElement of root?.children ?? [])
    {
        if ((rowElement as HTMLElement).dataset.rowKey && rowElement.firstElementChild)
        {
            observer.observe(rowElement.firstElementChild);
        }
    }
    untrack(_update);
    return () =>
    {
        owner.removeEventListener("scroll", onScroll);
        resize.disconnect();
        contentChanges.disconnect();
        observer?.disconnect();
        cancelAnimationFrame(frame);
        cancelAnimationFrame(contentFrame);
    };
});
function _transition(element: HTMLElement, item: Item): TransitionConfig
{
    return transitioning.has(itemKey(item)) ? rowMotion?.(element, item) ?? { duration: 0 } : { duration: 0 };
}
function _observe(element: HTMLElement): () => void
{
    observer?.observe(element);
    return () => observer?.unobserve(element);
}
function _follow(): void
{
    if (!viewport || !following)
    {
        return;
    }
    const target = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
    // Already within the bottom tolerance or elastically overscrolling past the bottom:
    // avoid writing scrollTop so native macOS rubber-banding is never cancelled or fought.
    if (target - viewport.scrollTop <= 2)
    {
        void followPosition.set(target, { instant: true });
        followReady = true;
        return;
    }
    if (!smoothFollow || !$motion || !followReady)
    {
        viewport.scrollTop = target;
        void followPosition.set(target, { instant: true });
        followReady = true;
    }
    else if (target !== followPosition.target)
    {
        followPosition.target = target;
    }
}
function _layoutTop(element: HTMLElement): number
{
    let y = 0;
    let current: HTMLElement | null = element;
    while (current)
    {
        y += current.offsetTop;
        const parent = current.offsetParent as HTMLElement | null;
        if (parent)
        {
            y += parent.clientTop;
        }
        current = parent;
    }
    return y;
}
function _top(): number
{
    if (!viewport || !root)
    {
        return 0;
    }
    // Compute in unscaled CSS layout pixels so ancestor transform scales (e.g. popover enter motion)
    // never distort virtual window indices or scroll anchoring.
    return viewport.scrollTop - (_layoutTop(root) - _layoutTop(viewport) - viewport.clientTop);
}
function _pixelToMetric(
    pixel: number,
    topPad: number,
    measuredTotal: number,
    metricSpan: number,
    bottomPad: number
): number
{
    if (pixel <= topPad)
    {
        return pixel;
    }
    if (pixel >= topPad + measuredTotal)
    {
        return topPad + metricSpan + Math.min(bottomPad, pixel - topPad - measuredTotal);
    }
    return topPad + layout.metricAtOffset(pixel - topPad);
}
function _readScrollMetric(): ScrollMetric | null
{
    // Once every row has been measured (e.g. short conversations), exact pixel scrollHeight
    // is already stable and reflects expanded disclosures without estimation bias.
    if (!viewport || !root || layout.length === 0 || layout.allMeasured)
    {
        return null;
    }
    const scrollTop = viewport.scrollTop;
    const viewportHeight = viewport.clientHeight;
    const topPad = Math.max(0, scrollTop - _top());
    const measuredTotal = layout.total;
    // Measure trailing padding against live DOM root height so pre-ResizeObserver row growth
    // never inflates the immutable total metric.
    const bottomPad = Math.max(0, viewport.scrollHeight - topPad - root.offsetHeight);
    const metricSpan = layout.metricTotal;
    const total = topPad + metricSpan + bottomPad;
    const top = _pixelToMetric(scrollTop, topPad, measuredTotal, metricSpan, bottomPad);
    const bottom = _pixelToMetric(scrollTop + viewportHeight, topPad, measuredTotal, metricSpan, bottomPad);
    return {
        total,
        top,
        bottom,
        viewport: viewportHeight,
        overflow: viewport.scrollHeight > viewportHeight + 1
    };
}
function _scrollTopForMetric(targetMetric: number): number
{
    if (!viewport || !root || layout.length === 0)
    {
        return 0;
    }
    const topPad = Math.max(0, viewport.scrollTop - _top());
    const measuredTotal = layout.total;
    const metricSpan = layout.metricTotal;
    const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
    if (targetMetric <= topPad)
    {
        return Math.max(0, Math.min(maxScroll, targetMetric));
    }
    if (targetMetric >= topPad + metricSpan)
    {
        return Math.max(0, Math.min(maxScroll, topPad + measuredTotal + (targetMetric - topPad - metricSpan)));
    }
    return Math.max(0, Math.min(maxScroll, topPad + layout.offsetAtMetric(targetMetric - topPad)));
}
function _update(): void
{
    if (!viewport)
    {
        return;
    }
    const top = following && (!smoothFollow || !followReady)
        ? Math.max(0, layout.total - viewport.clientHeight)
        : Math.max(0, _top());
    const buffer = Math.max(overscan, viewport.clientHeight);
    start = layout.at(Math.max(0, top - buffer));
    end = Math.min(collection.length, layout.at(top + viewport.clientHeight + buffer) + 1);
    before = layout.offset(start);
    after = Math.max(0, layout.total - layout.offset(end));
    if (transitioning.size)
    {
        // eslint-disable-next-line svelte/prefer-svelte-reactivity -- Temporary membership lookup inside non-reactive pruning.
        const activeKeys = new Set(collection.slice(start, end).map(itemKey));
        for (const rowElement of root?.children ?? [])
        {
            const key = (rowElement as HTMLElement).dataset.rowKey;
            if (key)
            {
                activeKeys.add(key);
            }
        }
        for (const key of transitioning)
        {
            if (!activeKeys.has(key))
            {
                transitioning.delete(key);
            }
        }
    }
}
/**
 * Resolve a native message destination even when its row is outside the viewport.
 */
export function destination(key: string): number | null
{
    if (!viewport || !root)
    {
        return null;
    }
    const index = layout.index(key);
    if (index < 0)
    {
        return null;
    }
    return Math.max(
        0,
        Math.min(
            viewport.scrollHeight - viewport.clientHeight,
            viewport.scrollTop - _top() + layout.offset(index) - 20
        )
    );
}
export function indexAtTop(inset = 32): number
{
    return layout.at(Math.max(0, _top() + inset));
}
export function ensureVisible(index: number, inset = 0, center = false): void
{
    if (!viewport || !root || index < 0 || index >= collection.length)
    {
        return;
    }
    const top = viewport.scrollTop - _top() + layout.offset(index);
    const bottom = top + layout.offset(index + 1) - layout.offset(index);
    if (center)
    {
        viewport.scrollTop = Math.max(0, top - (viewport.clientHeight + inset) / 2 + (bottom - top) / 2);
    }
    else if (top < viewport.scrollTop + inset)
    {
        viewport.scrollTop = Math.max(0, top - inset);
    }
    else if (bottom > viewport.scrollTop + viewport.clientHeight)
    {
        viewport.scrollTop = bottom - viewport.clientHeight;
    }
    _update();
}
</script>
<div bind:this={root} class="virtual-list">
    <div aria-hidden="true" style:height={`${before}px`}></div>
    {#each renderedRows as { item, key, height, index } (key)}
        <div
            class="virtual-row"
            data-row-key={key}
            style:--virtual-placeholder-height={`${height}px`}
            transition:_transition={item}
            onintroend={event =>
            {
                transitioning.delete(key);
                const rowContent = event.currentTarget.firstElementChild;
                if (rowContent instanceof HTMLElement && !rowContent.querySelector('[data-source-loading="true"]'))
                {
                    if (layout.measure(key, rowContent.getBoundingClientRect().height) !== 0)
                    {
                        layoutVersion++;
                        _update();
                        if (ownsScrollMetric)
                        {
                            metricRegistry?.notify();
                        }
                    }
                }
                if (following)
                {
                    _follow();
                }
            }}
            onoutroend={() => transitioning.delete(key)}
        >
            <div class="virtual-row-content" data-measure-key={key} {@attach _observe}>
                {@render children(item, index)}
            </div>
        </div>
    {/each}
    <div aria-hidden="true" style:height={`${after}px`}></div>
</div>
<style>
.virtual-list { min-width: 0; overflow-anchor: none; }
/* Estimates reserve space only until content arrives, never override rendered geometry. */
.virtual-row:has(:global([data-source-loading="true"])) { min-height: var(--virtual-placeholder-height); }
.virtual-row { display: grid; grid-template-rows: 1fr; }
.virtual-row-content { display: flow-root; min-width: 0; min-height: 0; }
</style>
