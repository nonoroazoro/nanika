<script lang="ts">
import { Motion } from "./Motion";
import { uiActivity } from "../../ui/activity";

const { container, target, revision = 0 }: {
    container: HTMLElement | null;
    target: HTMLElement | null;
    revision?: number;
} = $props();
let surface = $state<HTMLDivElement>();
let _previousTarget: HTMLElement | null = null;
let _lastGeometry: Record<string, string> | null = null;
let _wasHidden = false;

// Only DOM geometry is synchronized here. Selection and scrolling belong to the caller.
$effect(() =>
{
    const element = surface;
    if (!element)
    {
        return;
    }
    const geometry = new Motion(element);
    const visibility = new Motion(element);
    $effect(() =>
    {
        const owner = container;
        const destination = target;
        void revision;
        if (!$uiActivity.visible)
        {
            _wasHidden = true;
            geometry.settle();
            visibility.settle();
            return;
        }
        if (!owner || !destination || !owner.contains(destination))
        {
            visibility.to({ opacity: "0" }, "--motion-exit", true);
            geometry.to(
                { transform: "translate3d(0px, 0px, 0px)", width: "0px", height: "0px" },
                "--motion-selection",
                true
            );
            _lastGeometry = null;
            _previousTarget = null;
            return;
        }
        const returningFromHidden = _wasHidden;
        _wasHidden = false;
        const targetChanged = destination !== _previousTarget;
        const continuing = !returningFromHidden && Boolean(_previousTarget?.isConnected)
            && getComputedStyle(element).opacity !== "0";
        _place(element, owner, destination, geometry, !continuing || !targetChanged);
        visibility.to({ opacity: "1" }, "--motion-enter", returningFromHidden);
        _previousTarget = destination;
        const observer = new ResizeObserver(() => _place(element, owner, destination, geometry, true));
        observer.observe(owner);
        observer.observe(destination);
        return () => observer.disconnect();
    });
    return () =>
    {
        _lastGeometry = null;
        geometry.destroy();
        visibility.destroy();
    };
});

import { documentOffset } from "../../ui/layout-offset";

function _snapHalfPixel(value: number): number
{
    return Math.round(value * 2) / 2;
}

function _layoutBox(owner: HTMLElement, destination: HTMLElement): {
    x: number;
    y: number;
    width: number;
    height: number;
}
{
    const width = destination.offsetWidth || destination.clientWidth;
    const height = destination.offsetHeight || destination.clientHeight;
    if (destination.offsetWidth === 0 && destination.offsetHeight === 0)
    {
        return { x: 0, y: 0, width: 0, height: 0 };
    }
    let x = destination.clientLeft;
    let y = destination.clientTop;
    let current: HTMLElement | null = destination;
    let reachedOwner = false;
    while (current)
    {
        const parent = current.offsetParent as HTMLElement | null;
        x += current.offsetLeft;
        y += current.offsetTop;
        if (parent === owner)
        {
            reachedOwner = true;
            break;
        }
        if (parent)
        {
            x += parent.clientLeft;
            y += parent.clientTop;
        }
        current = parent;
    }
    if (!reachedOwner)
    {
        const ownerOffset = documentOffset(owner);
        const destOffset = documentOffset(destination);
        x = destOffset.x - ownerOffset.x - owner.clientLeft + destination.clientLeft;
        y = destOffset.y - ownerOffset.y - owner.clientTop + destination.clientTop;
    }
    return {
        x: _snapHalfPixel(x),
        y: _snapHalfPixel(y),
        width: _snapHalfPixel(width),
        height: _snapHalfPixel(height)
    };
}

function _place(element: HTMLElement, owner: HTMLElement, destination: HTMLElement, motion: Motion, snap: boolean): void
{
    const box = _layoutBox(owner, destination);
    const style = getComputedStyle(destination);
    const next = {
        transform: `translate3d(${box.x}px, ${box.y}px, 0px)`,
        width: `${box.width}px`,
        height: `${box.height}px`,
        "border-top-left-radius": style.borderTopLeftRadius,
        "border-top-right-radius": style.borderTopRightRadius,
        "border-bottom-right-radius": style.borderBottomRightRadius,
        "border-bottom-left-radius": style.borderBottomLeftRadius
    };
    const keys = Object.keys(next) as (keyof typeof next)[];
    if (_lastGeometry && keys.every(key => _lastGeometry![key] === next[key]))
    {
        return;
    }
    _lastGeometry = next;
    motion.to(next, "--motion-selection", snap);
}
</script>

<div class="selection-highlight" bind:this={surface} aria-hidden="true"></div>

<style>
.selection-highlight { position: absolute; top: 0; left: 0; z-index: 1; contain: layout style; pointer-events: none; opacity: 0; background: var(--surface-selected); }
</style>
