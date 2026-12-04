<script lang="ts">
import { localization } from "../../localization/state.svelte";
const { source, alt, title, unavailable = false }: {
    source: string | null;
    alt: string;
    title?: string | null;
    unavailable?: boolean;
} = $props();
let imageElement = $state<HTMLImageElement>();
let loaded = $state<string | null>(null);
let synced = $state<string | null>(null);
let failed = $state<string | null>(null);
const ready = $derived(!!source && loaded === source && failed !== source && !unavailable);
const broken = $derived(unavailable || !!source && failed === source);

$effect(() =>
{
    if (
        source && imageElement?.getAttribute("src") === source && imageElement.complete && imageElement.naturalWidth > 0
    )
    {
        loaded = source;
        synced = source;
    }
});
</script>

<span class="message-image" role="group" aria-label={alt}>
    {#if source && !unavailable && failed !== source}
        <img
            bind:this={imageElement}
            src={source}
            {alt}
            title={title ?? undefined}
            class:ready
            class:synced={synced === source}
            loading="lazy"
            decoding="async"
            referrerpolicy="no-referrer"
            onload={event =>
            {
                loaded = event.currentTarget.getAttribute("src");
            }}
            onerror={event =>
            {
                failed = event.currentTarget.getAttribute("src");
            }}
        />
    {/if}
    <span class="image-status" class:concealed={ready} aria-hidden={ready} role={ready ? undefined : "status"}>
        {localization.text({ message: broken ? "conversation-image-unavailable" : "view-loading-items" })}
        {#if broken && alt}: {alt}{/if}
    </span>
</span>

<style>
/* Decode, failure and retry share one footprint; following text never waits for intrinsic image dimensions. */
.message-image { position: relative; display: inline-flex; width: min(100%, 36rem); aspect-ratio: 16 / 9; vertical-align: middle; align-items: center; justify-content: center; overflow: hidden; border-radius: var(--radius-row); background: var(--surface-hovered); }
img { position: absolute; inset: 0; display: block; width: 100%; height: 100%; object-fit: contain; opacity: 0; transition: opacity var(--motion-enter) var(--motion-ease); }
img.ready { opacity: 1; }
img.synced { transition: none; }
.image-status { padding: 1rem; color: var(--text-secondary); overflow-wrap: anywhere; opacity: 1; transition: opacity var(--motion-enter) var(--motion-ease); }
.image-status.concealed { opacity: 0; pointer-events: none; }
:global(:root[data-ui-active="false"]) img, :global(:root[data-ui-active="false"]) .image-status { transition: none; }
@media (prefers-reduced-motion: reduce) { img, .image-status { transition: none; } }
</style>
