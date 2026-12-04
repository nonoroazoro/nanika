<script lang="ts">
import { Motion } from "./Motion";
import { uiActivity } from "../../ui/activity";

const { container, target }: {
    container: HTMLElement | null;
    target: HTMLElement | null;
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
        const continuing = !returningFromHidden && Boolean(_previousTarget?.isConnected)
            && getComputedStyle(element).opacity !== "0";
        _place(element, owner, destination, geometry, !continuing);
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

function _snapHalfPixel(value: number): number
{
    return Math.round(value * 2) / 2;
}

function _place(element: HTMLElement, owner: HTMLElement, destination: HTMLElement, motion: Motion, snap: boolean): void
{
    const bounds = owner.getBoundingClientRect();
    const rect = destination.getBoundingClientRect();
    const style = getComputedStyle(destination);
    const x = _snapHalfPixel(rect.left - bounds.left - owner.clientLeft + destination.clientLeft);
    const y = _snapHalfPixel(rect.top - bounds.top - owner.clientTop + destination.clientTop);
    const width = _snapHalfPixel(rect.width || destination.clientWidth);
    const height = _snapHalfPixel(rect.height || destination.clientHeight);
    const next = {
        transform: `translate3d(${x}px, ${y}px, 0px)`,
        width: `${width}px`,
        height: `${height}px`,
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
