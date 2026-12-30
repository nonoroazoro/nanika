<script lang="ts">
import { hasSettledGroup, markSettledGroup } from "./settledPreviewGroups";
import type { DetailView } from "../../generated/DetailView";
import fileIcon from "../../assets/content-file.png";
import CachedFileIcon from "./CachedFileIcon.svelte";

const { files, resourceOrigin, extensionId, groupKey }: {
    files: Extract<DetailView["content"], { kind: "files"; }>["files"];
    resourceOrigin: string;
    extensionId: string;
    groupKey: string;
} = $props();
let completion = $state<{ key: string; indices: number[]; } | null>(null);
const ready = $derived(
    (completion?.key === groupKey && completion.indices.length === files.length) || hasSettledGroup(groupKey)
);
const handlers = $derived.by(() =>
{
    const key = groupKey;
    return files.map((_, index) => () => markReady(key, index));
});

function markReady(key: string, index: number): void
{
    if (key !== groupKey)
    {
        return;
    }
    const indices = completion?.key === key ? completion.indices : [];
    if (!indices.includes(index))
    {
        completion = { key, indices: [...indices, index] };
        if (completion.indices.length === files.length)
        {
            markSettledGroup(key);
        }
    }
}
</script>

<div class={["collection-stack", { ready }]} aria-hidden="true">
    {#each files as file, index (index)}
        <div class="collection-card">
            <img class="placeholder" src={fileIcon} alt="" decoding="async" />
            <div class="artwork">
                <CachedFileIcon
                    reference={file.icon}
                    {resourceOrigin}
                    {extensionId}
                    collection
                    onReady={ready ? undefined : handlers[index]}
                />
            </div>
        </div>
    {/each}
</div>

<style>
.collection-stack { display: flex; isolation: isolate; width: min(100%, 15rem); height: 7rem; align-items: center; justify-content: center; }
.collection-stack > .collection-card { position: relative; display: grid; place-items: center; flex: 0 0 5.5rem; height: 5.5rem; min-width: 0; margin: 0 -0.5rem; }
.collection-stack > .collection-card:first-child { transform: translateY(0.25rem) rotate(-4deg); }
.collection-stack > .collection-card:last-child { transform: translateY(0.25rem) rotate(4deg); }
.collection-stack > .collection-card:nth-child(1) { z-index: 0; }
.collection-stack > .collection-card:nth-child(2) { z-index: 1; }
.collection-stack > .collection-card:nth-child(3) { z-index: 2; }
.placeholder { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; opacity: 1; transition: opacity var(--motion-enter) var(--motion-ease); }
.artwork { width: 100%; height: 100%; opacity: 0; transition: opacity var(--motion-enter) var(--motion-ease); }
.ready .artwork { opacity: 1; }
.ready .placeholder { opacity: 0; pointer-events: none; }
:global(:root[data-ui-active="false"]) :is(.placeholder, .artwork) { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .placeholder, .artwork { transition: none; }
}
</style>
