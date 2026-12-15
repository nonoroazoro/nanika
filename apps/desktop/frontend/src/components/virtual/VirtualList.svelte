<script lang="ts" generics="Item">
import { flushSync, onDestroy, untrack } from "svelte";
import { Spring } from "svelte/motion";
import { SvelteMap } from "svelte/reactivity";
import { motionAvailability } from "../motion/policy";
import { getScrollMetricRegistry } from "../ui/scroll-metric";
import type { Snippet } from "svelte";
import type { TransitionConfig } from "svelte/transition";
import type { ScrollMetric } from "../ui/ScrollMetric";
import { documentOffset } from "../../ui/layout-offset";
import type { VirtualCollection } from "./VirtualCollection";
import { VirtualLayout } from "./VirtualLayout";
import {
    computeVisibleWindow,
    selectStagedCommitKeys,
    shouldFlushStagedForViewport,
    shouldStageRow
} from "./virtual-staging";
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
    virtualizeAbove = 0,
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
    virtualizeAbove?: number;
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
            _writeScrollTop(next);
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
const stagedSlots = new SvelteMap<string, number>();
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Staged heights commit in batches without reactive overhead.
const stagedMeasured = new Map<string, number>();
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Mounted key snapshot is internal to window transitions.
let previousMountedKeys = new Set<string>();
let start = $state(0);
let end = $state(0);
let before = $state(0);
let after = $state(0);
let observer: ResizeObserver | undefined;
let frame = 0;
let measurementPending = false;
let followPending = false;
let scrollActive = false;
let idleTimer: ReturnType<typeof setTimeout> | undefined;
let loadingQueued = false;
let committingStaged = false;
let programmaticScrollTarget: number | null = null;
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
                stagedSlots.clear();
                stagedMeasured.clear();
                previousMountedKeys.clear();
                clearTimeout(idleTimer);
                idleTimer = undefined;
                scrollActive = false;
                loadingQueued = false;
                programmaticScrollTarget = null;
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
            if (_update() && !committingStaged)
            {
                _commitStaged(true);
            }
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
    let effectActive = true;
    let contentFrame = 0;
    const onScroll = () =>
    {
        if (programmaticScrollTarget !== null)
        {
            const target = programmaticScrollTarget;
            programmaticScrollTarget = null;
            const maxScroll = Math.max(0, owner.scrollHeight - owner.clientHeight);
            if (
                Math.abs(owner.scrollTop - target) <= 1 || (target >= maxScroll - 1 && owner.scrollTop >= maxScroll - 1)
            )
            {
                _scheduleUpdate(false);
                return;
            }
        }
        scrollActive = true;
        _armIdleCommit();
        _scheduleUpdate(false);
    };
    const onWheel = () =>
    {
        scrollActive = true;
        _armIdleCommit();
    };
    const onScrollEnd = () => _commitStaged(false);
    owner.addEventListener("scroll", onScroll, { passive: true });
    owner.addEventListener("wheel", onWheel, { passive: true });
    owner.addEventListener("scrollend", onScrollEnd, { passive: true });
    const resize = new ResizeObserver(() => _scheduleUpdate(true));
    resize.observe(owner);
    if (ownsScrollMetric && owner.firstElementChild)
    {
        // Trailing clearance and sibling rows outside the virtual list resize the scroll content
        // without changing viewport.clientHeight; follow bottom and refresh the scroll metric here.
        resize.observe(owner.firstElementChild, { box: "border-box" });
    }
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- Coalesced loading targets outside reactive graph.
    const pendingLoadingTargets = new Set<HTMLElement>();
    // Worker results and async loading gates can settle without a container resize.
    // Flush loading completions in a microtask so measurement compensation runs before paint.
    const contentChanges = new MutationObserver(records =>
    {
        let sawLoadingChange = false;
        for (const record of records)
        {
            if (record.type === "attributes" && record.attributeName === "data-source-loading")
            {
                sawLoadingChange = true;
                const targetElement = record.target instanceof Element
                    ? record.target
                    : record.target.parentElement;
                const rowContent = targetElement?.closest<HTMLElement>(".virtual-row-content");
                if (rowContent && element.contains(rowContent))
                {
                    pendingLoadingTargets.add(rowContent);
                }
            }
        }
        if (sawLoadingChange)
        {
            if (!loadingQueued)
            {
                loadingQueued = true;
                queueMicrotask(() =>
                {
                    loadingQueued = false;
                    if (!effectActive || !root)
                    {
                        pendingLoadingTargets.clear();
                        return;
                    }
                    const targets: Array<{ element: HTMLElement; }> = [];
                    for (const rowContent of pendingLoadingTargets)
                    {
                        if (rowContent.isConnected)
                        {
                            targets.push({ element: rowContent });
                        }
                    }
                    pendingLoadingTargets.clear();
                    if (targets.length > 0)
                    {
                        _measureRows(targets);
                    }
                });
            }
            return;
        }
        if (following)
        {
            cancelAnimationFrame(contentFrame);
            contentFrame = requestAnimationFrame(() =>
            {
                if (effectActive && following)
                {
                    untrack(_follow);
                }
            });
        }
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
        _measureRows(entries.map(entry => ({
            element: entry.target as HTMLElement
        })));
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
        effectActive = false;
        owner.removeEventListener("scroll", onScroll);
        owner.removeEventListener("wheel", onWheel);
        owner.removeEventListener("scrollend", onScrollEnd);
        clearTimeout(idleTimer);
        idleTimer = undefined;
        stagedSlots.clear();
        stagedMeasured.clear();
        pendingLoadingTargets.clear();
        previousMountedKeys.clear();
        scrollActive = false;
        loadingQueued = false;
        programmaticScrollTarget = null;
        resize.disconnect();
        contentChanges.disconnect();
        observer?.disconnect();
        cancelAnimationFrame(frame);
        cancelAnimationFrame(contentFrame);
        measurementPending = false;
        followPending = false;
    };
});
function _writeScrollTop(next: number): void
{
    if (!viewport)
    {
        return;
    }
    const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
    const clamped = Math.max(0, Math.min(maxScroll, next));
    if (Math.abs(viewport.scrollTop - clamped) < 0.25)
    {
        return;
    }
    programmaticScrollTarget = clamped;
    viewport.scrollTop = clamped;
}
function _shouldVirtualize(): boolean
{
    return virtualizeAbove <= 0 || collection.length > virtualizeAbove;
}
function _armIdleCommit(): void
{
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => _commitStaged(false), 120);
}
function _commitStaged(forceAll: boolean): void
{
    clearTimeout(idleTimer);
    idleTimer = undefined;
    if (!forceAll)
    {
        scrollActive = false;
    }
    if (committingStaged || stagedSlots.size === 0 || !viewport || !root)
    {
        return;
    }
    const commitKeys = selectStagedCommitKeys(stagedSlots.keys(), stagedMeasured, forceAll, following);
    if (commitKeys.length === 0)
    {
        return;
    }
    committingStaged = true;
    try
    {
        const top = _top();
        const anchor = layout.at(top);
        let totalCompensation = 0;
        let changed = false;
        for (const key of commitKeys)
        {
            stagedSlots.delete(key);
            const measured = stagedMeasured.get(key);
            stagedMeasured.delete(key);
            if (measured === undefined)
            {
                continue;
            }
            const index = layout.index(key);
            const rowOffset = layout.offset(index);
            const delta = layout.measure(key, measured, true);
            if (delta !== 0)
            {
                changed = true;
                if (index < anchor || (index === anchor && rowOffset < top - 1))
                {
                    totalCompensation += delta;
                }
            }
        }
        flushSync(() =>
        {
            if (changed)
            {
                layoutVersion++;
            }
        });
        if (following)
        {
            untrack(_follow);
        }
        else if (anchorMeasurements && totalCompensation !== 0)
        {
            _writeScrollTop(viewport.scrollTop + totalCompensation);
        }
        flushSync(() =>
        {
            _update();
        });
        if (ownsScrollMetric)
        {
            metricRegistry?.notify();
        }
    }
    finally
    {
        committingStaged = false;
    }
}
function _scheduleUpdate(follow: boolean): void
{
    followPending = followPending || follow;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() =>
    {
        const shouldFollow = followPending;
        followPending = false;
        let needsCommit = false;
        // Flush spacer geometry before this frame paints.
        flushSync(() =>
        {
            if (measurementPending)
            {
                layoutVersion++;
            }
            measurementPending = false;
            needsCommit = _update();
        });
        if (needsCommit && !committingStaged)
        {
            _commitStaged(true);
        }
        // Synchronously measure newly mounted non-staged rows so frame 0 paints compensated.
        if (!following && anchorMeasurements && root)
        {
            const unmeasured: Array<{ element: HTMLElement; loading?: boolean; }> = [];
            for (const rowElement of root.children)
            {
                const rowContent = rowElement.firstElementChild;
                if (!(rowContent instanceof HTMLElement))
                {
                    continue;
                }
                const key = rowContent.dataset.measureKey;
                if (
                    !key || stagedSlots.has(key) || transitioning.has(key) || layout.isMeasured(key)
                    || rowContent.querySelector('[data-source-loading="true"]')
                )
                {
                    continue;
                }
                unmeasured.push({ element: rowContent, loading: false });
            }
            if (unmeasured.length > 0)
            {
                _measureRows(unmeasured);
            }
        }
        if (shouldFollow && following)
        {
            untrack(_follow);
        }
        if (ownsScrollMetric)
        {
            metricRegistry?.notify();
        }
    });
}
function _measureRows(targets: Iterable<{ element: HTMLElement; height?: number; loading?: boolean; }>): void
{
    if (!viewport || !root)
    {
        return;
    }
    const top = _top();
    const anchor = layout.at(top);
    const scaleY = viewport.offsetHeight > 0
        ? viewport.getBoundingClientRect().height / viewport.offsetHeight
        : 1;
    const invScaleY = Math.abs(scaleY - 1) > 0.001 && scaleY > 0.1 ? 1 / scaleY : 1;
    let immediateCompensation = 0;
    let changed = false;
    let shouldCommitStaged = false;
    for (const { element: rowContent, height: observedHeight, loading: knownLoading } of targets)
    {
        const key = rowContent.dataset.measureKey;
        if (!key || transitioning.has(key))
        {
            continue;
        }
        const loading = knownLoading ?? Boolean(rowContent.querySelector('[data-source-loading="true"]'));
        const height = observedHeight ?? rowContent.getBoundingClientRect().height * invScaleY;
        if (stagedSlots.has(key))
        {
            // Keep staged rows isolated from layout/scrollTop until scroll becomes idle.
            if (!loading && Number.isFinite(height) && height > 0)
            {
                stagedMeasured.set(key, height);
                if (!scrollActive)
                {
                    shouldCommitStaged = true;
                }
            }
            continue;
        }
        if (loading && height <= layout.height(key) + 0.5)
        {
            continue;
        }
        const index = layout.index(key);
        const wasMeasured = layout.isMeasured(key);
        if (wasMeasured && Math.abs(height - layout.height(key)) < 0.25)
        {
            continue;
        }
        const rowOffset = layout.offset(index);
        const delta = layout.measure(key, height, !loading);
        if (delta !== 0)
        {
            changed = true;
            if (index < anchor || (index === anchor && rowOffset < top - 1 && !wasMeasured))
            {
                immediateCompensation += delta;
            }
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
        _writeScrollTop(viewport.scrollTop + immediateCompensation);
    }
    if (shouldCommitStaged)
    {
        _commitStaged(false);
    }
    if (changed)
    {
        measurementPending = true;
        if (ownsScrollMetric)
        {
            metricRegistry?.notify();
        }
        _scheduleUpdate(true);
    }
}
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
        _writeScrollTop(target);
        void followPosition.set(target, { instant: true });
        followReady = true;
    }
    else if (target !== followPosition.target)
    {
        followPosition.target = target;
    }
}
function _top(): number
{
    if (!viewport || !root)
    {
        return 0;
    }
    // Compute in unscaled CSS layout pixels so ancestor transform scales (e.g. popover enter motion)
    // never distort virtual window indices or scroll anchoring.
    return viewport.scrollTop - (documentOffset(root).y - documentOffset(viewport).y - viewport.clientTop);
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
function _update(): boolean
{
    if (!viewport)
    {
        return false;
    }
    if (!_shouldVirtualize())
    {
        start = 0;
        end = collection.length;
        before = 0;
        after = 0;
        // eslint-disable-next-line svelte/prefer-svelte-reactivity -- Internal mounted key cache outside reactive graph.
        const nextMounted = new Set<string>();
        for (let i = 0; i < collection.length; i++)
        {
            const item = collection.at(i);
            if (item)
            {
                nextMounted.add(itemKey(item));
            }
        }
        previousMountedKeys = nextMounted;
        if (stagedSlots.size > 0)
        {
            stagedSlots.clear();
            stagedMeasured.clear();
        }
        return false;
    }
    const topPad = root ? documentOffset(root).y - documentOffset(viewport).y - viewport.clientTop : 0;
    const trailing = root && viewport.scrollHeight > viewport.clientHeight + 1
        ? Math.max(0, viewport.scrollHeight - topPad - root.offsetHeight)
        : 0;
    const top = following && (!smoothFollow || !followReady)
        ? Math.max(0, layout.total + trailing - viewport.clientHeight)
        : Math.max(0, _top());
    const buffer = Math.max(overscan, viewport.clientHeight);
    const { start: nextStart, end: nextEnd } = computeVisibleWindow({
        totalItems: collection.length,
        top,
        viewportHeight: viewport.clientHeight,
        buffer,
        hysteresis: 400,
        previousStart: start,
        previousEnd: end,
        hasPrevious: previousMountedKeys.size > 0,
        indexAtOffset: offset => layout.at(offset)
    });
    const nextBefore = layout.offset(nextStart);
    const nextAfter = Math.max(0, layout.total - layout.offset(nextEnd));
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- Temporary mounted key snapshot outside reactive graph.
    const nextMountedKeys = new Set<string>();
    for (let i = nextStart; i < nextEnd; i++)
    {
        const item = collection.at(i);
        if (!item)
        {
            continue;
        }
        const key = itemKey(item);
        nextMountedKeys.add(key);
        const rowHeight = layout.height(key);
        if (
            shouldStageRow({
                following,
                anchorMeasurements,
                scrollActive,
                wasMounted: previousMountedKeys.has(key),
                isMeasured: layout.isMeasured(key),
                alreadyStaged: stagedSlots.has(key),
                rowBottom: layout.offset(i) + rowHeight,
                viewportTop: top
            })
        )
        {
            stagedSlots.set(key, rowHeight);
        }
    }
    for (const stagedKey of stagedSlots.keys())
    {
        if (!nextMountedKeys.has(stagedKey))
        {
            stagedSlots.delete(stagedKey);
            stagedMeasured.delete(stagedKey);
        }
    }
    start = nextStart;
    end = nextEnd;
    before = nextBefore;
    after = nextAfter;
    previousMountedKeys = nextMountedKeys;
    const needsStagedCommit = stagedSlots.size > 0 && shouldFlushStagedForViewport(
        stagedSlots.entries(),
        stagedKey =>
        {
            const index = layout.index(stagedKey);
            return index >= 0 ? layout.offset(index) : null;
        },
        top,
        following
    );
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
    return needsStagedCommit;
}
/**
 * Programmatically scroll the viewport while preserving VirtualList's scroll-owner handshake.
 */
export function scrollToOffset(top: number): void
{
    _writeScrollTop(top);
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
    if (stagedSlots.size > 0)
    {
        _commitStaged(true);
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
    if (stagedSlots.size > 0)
    {
        _commitStaged(true);
    }
    const targetItem = collection.at(index);
    let top = viewport.scrollTop - _top() + layout.offset(index);
    let bottom = top + layout.offset(index + 1) - layout.offset(index);
    if (targetItem !== undefined)
    {
        const targetKey = itemKey(targetItem);
        for (const child of root.children)
        {
            if (child instanceof HTMLElement && child.dataset.rowKey === targetKey && child.offsetHeight > 0)
            {
                top = documentOffset(child).y - documentOffset(viewport).y - viewport.clientTop;
                bottom = top + child.offsetHeight;
                break;
            }
        }
    }
    if (center)
    {
        _writeScrollTop(Math.max(0, top - (viewport.clientHeight + inset) / 2 + (bottom - top) / 2));
    }
    else if (top < viewport.scrollTop + inset)
    {
        _writeScrollTop(Math.max(0, top - inset));
    }
    else if (bottom > viewport.scrollTop + viewport.clientHeight)
    {
        _writeScrollTop(bottom - viewport.clientHeight);
    }
    if (_update() && !committingStaged)
    {
        _commitStaged(true);
    }
}
</script>
<div bind:this={root} class="virtual-list">
    <div aria-hidden="true" style:height={`${before}px`}></div>
    {#each renderedRows as { item, key, height, index } (key)}
        {@const stagedHeight = stagedSlots.get(key)}
        <div
            class="virtual-row"
            class:staged={stagedHeight !== undefined}
            data-row-key={key}
            style:--virtual-placeholder-height={`${height}px`}
            style:--virtual-staged-height={stagedHeight !== undefined ? `${stagedHeight}px` : undefined}
            transition:_transition={item}
            onintroend={event =>
            {
                transitioning.delete(key);
                const rowContent = event.currentTarget.firstElementChild;
                if (rowContent instanceof HTMLElement)
                {
                    _measureRows([{ element: rowContent }]);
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
.virtual-row.staged { display: block; height: var(--virtual-staged-height); overflow: hidden; }
.virtual-row-content { display: flow-root; min-width: 0; min-height: 0; }
</style>
