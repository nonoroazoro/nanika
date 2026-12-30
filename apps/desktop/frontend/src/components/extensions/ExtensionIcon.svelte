<script lang="ts">
import { fitIcon } from "morphicons";
import MorphIcon from "../icons/MorphIcon.svelte";

import type { Snippet } from "svelte";

const placeholderIcon = fitIcon("M13 8H8v6a3 3 0 1 0 0 6v4h6a3 3 0 1 1 6 0h4v-6a3 3 0 1 0 0-6V8h-5a3 3 0 1 0-6 0Z", 32);
const { src, fallback }: { src: string | null; fallback?: Snippet; } = $props();
let failed = $state<string | null>(null);
let loaded = $state<string | null>(null);
let element = $state<HTMLImageElement>();

$effect(() =>
{
    // Cached images can already be drawable before their queued load event fires.
    if (src && element?.getAttribute("src") === src && element.complete && element.naturalWidth > 0)
    {
        loaded = src;
    }
});
</script>

{#if !src || failed !== src}
    <img
        bind:this={element}
        src={src ?? undefined}
        class={{ pending: !src || loaded !== src }}
        alt=""
        aria-hidden="true"
        decoding="async"
        onload={event =>
        {
            const image = event.currentTarget;
            if (
                image instanceof HTMLImageElement && image.getAttribute("src") === src && image.complete
                && image.naturalWidth > 0
            )
            {
                loaded = src;
            }
        }}
        onerror={() =>
        {
            failed = src;
        }}
    />
{:else if fallback}
    {@render fallback()}
{:else}
    <span class="fallback"><MorphIcon icon={placeholderIcon} size="100%" strokeWidth={1.125} /></span>
{/if}

<style>
img, .fallback { display: block; width: var(--icon-size); height: var(--icon-size); object-fit: contain; color: var(--text-secondary); filter: saturate(var(--icon-saturation)); }
.fallback { border-radius: 22%; background: color-mix(in srgb, var(--text-secondary) 12%, transparent); }
.pending { visibility: hidden; }
</style>
