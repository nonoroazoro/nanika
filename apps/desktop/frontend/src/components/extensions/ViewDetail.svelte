<script lang="ts">
import { localization } from "../../localization/state.svelte";
import type { TextPresentation } from "../../localization/TextPresentation";
import TextPreview from "./TextPreview.svelte";
import type { DetailView } from "../../generated/DetailView";
import CachedFileIcon from "./CachedFileIcon.svelte";
import FileCollectionPreview from "./FileCollectionPreview.svelte";
import CopyButton from "../ui/CopyButton.svelte";
import type { TextDocument } from "../../generated/TextDocument";
import type { TextRead } from "../../generated/TextRead";
import type { TextChunk } from "../../generated/TextChunk";

const COLLECTION_PREVIEW_LIMIT = 3;
const FILE_PATH_PREVIEW_LIMIT = 5;
const {
    presentation,
    textScope,
    detail,
    resourceOrigin,
    extensionId,
    busy,
    onReadText,
    onLanguageChange,
    viewport,
    revision
}: {
    presentation: TextPresentation;
    busy: boolean;
    onLanguageChange?: (document: TextDocument, language: string | null) => void;
    textScope: string;
    onReadText: (read: TextRead) => Promise<TextChunk>;
    viewport: HTMLElement | null;
    revision: number;
    detail: DetailView;
    resourceOrigin: string;
    extensionId: string;
} = $props();

function resolveImageSource(): string | null
{
    if (detail.content.kind !== "image")
    {
        return null;
    }
    return `${resourceOrigin}/${extensionId}/payload/${detail.content.source.path}`;
}

const title = $derived(detail.title === null ? null : presentation.text(detail.title, localization.locale));

const imageSource = $derived(resolveImageSource());
let imageElement = $state<HTMLImageElement>();
let loadedImage = $state<string | null>(null);
let failedImage = $state<string | null>(null);
let syncedImage = $state<string | null>(null);

$effect(() =>
{
    const src = imageSource;
    if (src && imageElement?.getAttribute("src") === src && imageElement.complete && imageElement.naturalWidth > 0)
    {
        loadedImage = src;
        syncedImage = src;
    }
});

const previewFiles = $derived(
    detail.content.kind === "files" ? detail.content.files.slice(0, COLLECTION_PREVIEW_LIMIT) : []
);
const previewKey = $derived(
    JSON.stringify([resourceOrigin, extensionId, previewFiles.map(file => [file.path, file.icon?.key])])
);
</script>

<article
    class={{ "image-detail": detail.content.kind === "image" }}
    aria-label={title ?? localization.text({ message: "view-details" })}
>
    {#if title && detail.content.kind !== "text"}<h2>{title}</h2>{/if}
    {#if detail.content.kind === "image" && imageSource}
        <div class="image-preview">
            {#if failedImage === imageSource}
                <span class="image-fallback">{localization.text({ message: "conversation-image-unavailable" })}</span>
            {:else}
                <img
                    bind:this={imageElement}
                    class={{ loaded: loadedImage === imageSource, synced: syncedImage === imageSource }}
                    src={imageSource}
                    alt={presentation.text(detail.content.alternative_text, localization.locale)}
                    decoding="async"
                    onload={event =>
                    {
                        const img = event.currentTarget;
                        if (img instanceof HTMLImageElement && img.getAttribute("src") === imageSource)
                        {
                            loadedImage = imageSource;
                        }
                    }}
                    onerror={() =>
                    {
                        failedImage = imageSource;
                    }}
                />
            {/if}
        </div>
    {:else if detail.content.kind === "text"}
        <TextPreview
            {title}
            scope={textScope}
            content={detail.content}
            {viewport}
            {busy}
            {revision}
            onRead={onReadText}
            {onLanguageChange}
        />
    {:else if detail.content.kind === "files"}
        {#if detail.content.files.length === 1}
            <div class="file-preview">
                <CachedFileIcon
                    reference={detail.content.files[0]?.icon ?? null}
                    {resourceOrigin}
                    {extensionId}
                    preview
                />
            </div>
            <ul class="files" aria-label={localization.text({ message: "view-files" })}>
                <li>
                    <span class="file-icon"><CachedFileIcon
                            reference={detail.content.files[0]?.icon ?? null}
                            {resourceOrigin}
                            {extensionId}
                        /></span>
                    <span>{detail.content.files[0]?.name}</span>
                </li>
            </ul>
        {:else}
            <div
                class="collection-preview"
                role="img"
                aria-label={localization.text({ message: "view-file-collection-label", args: { count: detail.content.files.length } })}
            >
                <FileCollectionPreview files={previewFiles} {resourceOrigin} {extensionId} groupKey={previewKey} />
            </div>
            <ul class="files" aria-label={localization.text({ message: "view-file-collection" })}>
                <li>
                    <span class="file-icon"><CachedFileIcon
                            reference={detail.content.files[0]?.icon ?? null}
                            {resourceOrigin}
                            {extensionId}
                        /></span>
                    <span>{
                        localization.text({ message: "view-file-count", args: { count: detail.content.files.length } })
                    }</span>
                </li>
            </ul>
        {/if}
    {/if}
    {#if detail.metadata.length || detail.content.kind === "files"}
        <dl>
            {#if detail.content.kind === "files"}
                <div>
                    <dt>
                        {
                            localization.text({ message: "view-file-paths", args: { count: detail.content.files.length } })
                        }
                    </dt>
                    <dd class="file-paths">
                        {#each detail.content.files.slice(0, FILE_PATH_PREVIEW_LIMIT) as file, index (index)}
                            <span>{file.path}</span>
                        {/each}
                        {#if detail.content.files.length > FILE_PATH_PREVIEW_LIMIT}
                            <span class="remaining-files">{
                                localization.text({
                                    message: "view-files-more",
                                    args: { count: detail.content.files.length - FILE_PATH_PREVIEW_LIMIT }
                                })
                            }</span>
                        {/if}
                    </dd>
                </div>
            {/if}
            {#each detail.metadata as entry, index (index)}
                {const value = $derived(presentation.text(entry.value, localization.locale))}
                <div>
                    <dt>{presentation.text(entry.title, localization.locale)}</dt>
                    <dd class={{ "with-tone": Boolean(entry.tone) }}>
                        {#if entry.tone}
                            <span class="metadata-tone" data-tone={entry.tone} aria-hidden="true"></span>
                        {/if}
                        <span>{value}</span>
                        {#if entry.copyable}
                            <CopyButton read={() => Promise.resolve(value)} revision={value} />
                        {/if}
                    </dd>
                </div>
            {/each}
        </dl>
    {/if}
</article>

<style>
article { min-width: 0; padding: var(--space-5); }
article.image-detail { display: flex; flex-direction: column; height: 100%; }
.image-detail > h2, .image-detail > dl { flex: 0 0 auto; }
article > :last-child { margin-bottom: 0; }
h2 { margin: 0 0 var(--space-3); font-size: var(--font-row); font-weight: 600; overflow-wrap: anywhere; }
.image-preview { position: relative; display: grid; place-items: center; flex: 1 0 auto; width: 100%; min-height: 12rem; max-height: 55vh; overflow: hidden; border: 1px solid var(--border-subtle); border-radius: var(--radius-row); background: var(--surface-raised); }
.image-preview img { position: absolute; inset: 0; display: block; width: 100%; height: 100%; object-fit: scale-down; opacity: 0; transition: opacity var(--motion-enter) var(--motion-ease); }
.image-preview img.loaded { opacity: 1; }
.image-preview img.synced { transition: none; }
.image-fallback { padding: var(--space-4); color: var(--text-secondary); font-size: var(--font-meta); text-align: center; }
:global(:root[data-ui-active="false"]) .image-preview img { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .image-preview img { transition: none; }
}
.files { display: grid; gap: var(--space-1); margin: 0; padding: 0; list-style: none; }
.files li { display: grid; grid-template-columns: 2rem minmax(0, 1fr); align-items: center; gap: var(--space-3); min-height: var(--row-height); padding: var(--space-2) 0; border-bottom: 1px solid var(--border-subtle); }
.files li:last-child { border-bottom: 0; }
.files + dl { margin-top: 0; }
.file-preview { margin-bottom: var(--space-3); }
.collection-preview { display: grid; min-height: 9rem; place-items: center; margin-bottom: var(--space-3); overflow: hidden; }
.file-icon { position: relative; display: grid; width: var(--icon-size); height: var(--icon-size); place-items: center; }
.files span { min-width: 0; overflow-wrap: anywhere; }
dl { margin-top: var(--space-6); font-size: var(--font-meta); }
dl div { display: grid; grid-template-columns: minmax(5.5rem, 32%) minmax(0, 1fr); gap: var(--space-3); padding: var(--space-2) 0; border-top: 1px solid var(--border-subtle); }
dt { min-width: 0; overflow-wrap: anywhere; color: var(--text-secondary); }
dd { min-width: 0; margin: 0; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; -webkit-user-select: text; user-select: text; }
dd.with-tone { display: inline-flex; align-items: flex-start; gap: 0.45rem; }
dd :global(.copy-control) { margin-inline-start: var(--space-1); }
dd.with-tone :global(.copy-control) { margin-inline-start: 0; }
.file-paths { display: grid; gap: var(--space-2); -webkit-user-select: text; user-select: text; }
.file-paths span { display: block; overflow-wrap: anywhere; white-space: pre-wrap; }
.remaining-files { color: var(--text-secondary); }
</style>
