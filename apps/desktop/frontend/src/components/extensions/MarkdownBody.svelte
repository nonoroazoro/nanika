<script lang="ts">
import { onDestroy, onMount, untrack } from "svelte";
import type { RootContent } from "hast";
import type { TextDocument } from "../../generated/TextDocument";
import type { TextRead } from "../../generated/TextRead";
import type { TextChunk } from "../../generated/TextChunk";
import { syntaxService } from "../../syntax/service";
import { TextDocumentModel } from "../../text/TextDocumentModel";
import { markdownParser } from "../../markdown/MarkdownParser";
import { uiActivity } from "../../ui/activity";
import { localization } from "../../localization/state.svelte";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";
import Button from "../ui/Button.svelte";
import MarkdownNodes from "./MarkdownNodes.svelte";

const { document, value, streaming, scope, viewport, revision, onRead, onOpenLocalFile }: {
    document: TextDocument;
    value: string;
    streaming: boolean;
    scope: string;
    viewport: HTMLElement | null;
    revision: number;
    onRead: (request: TextRead) => Promise<TextChunk>;
    onOpenLocalFile?: (target: string) => Promise<void>;
} = $props();
let model = $state.raw<TextDocumentModel | null>(null);
let source = $state("");
let complete = $state(false);
let nodes = $state.raw<RootContent[]>([]);
let failure = $state<string | null>(null);
let linkFailure = $state<string | null>(null);
let revoked = $state<{ key: string; revision: number; } | null>(null);
const owner = {};
const readSource = () => source;
onDestroy(() => markdownParser.release(owner));
const identity = $derived(JSON.stringify([scope, document.id, document.revision]));

onMount(() =>
    syntaxService.onInvalidation((invalidScope, id, keepRevision) =>
    {
        if (
            invalidScope === scope && (id === undefined || id === document.id)
            && (keepRevision === undefined || keepRevision !== document.revision)
        )
        {
            revoked = { key: identity, revision };
            model?.dispose();
            model = null;
            complete = false;
            failure = null;
            linkFailure = null;
            markdownParser.release(owner);
        }
    })
);

$effect(() =>
{
    if (!identity || !$uiActivity.visible || (revoked?.key === identity && revision <= revoked.revision))
    {
        return;
    }
    return untrack(() =>
    {
        const current = new TextDocumentModel(document, value);
        model = current;
        failure = null;
        linkFailure = null;
        _publish(current);
        return () =>
        {
            current.dispose();
        };
    });
});
$effect(() =>
{
    const current = model;
    if (current && !current.complete && !failure && $uiActivity.visible)
    {
        untrack(() =>
        {
            void _catchUp(current);
        });
    }
});
$effect(() =>
{
    const text = source;
    const incomplete = streaming || !complete;
    if (!$uiActivity.visible)
    {
        markdownParser.release(owner);
        return;
    }
    if (text.length === 0)
    {
        nodes = [];
        markdownParser.release(owner);
        return;
    }
    markdownParser.submit(owner, text, incomplete, next =>
    {
        nodes = next;
    });
});

function _publish(current: TextDocumentModel): void
{
    complete = current.complete;
    if (!streaming && !current.complete)
    {
        // Completed multi-chunk messages defer Markdown publication until all chunks arrive
        // so data-source-loading stays true without expanding DOM mid-load.
        return;
    }
    const next = current.chunks.join("");
    if (current.complete || next.length >= source.length)
    {
        source = next;
    }
}
async function _read(): Promise<number | null>
{
    const current = model;
    if (!current)
    {
        return null;
    }
    try
    {
        await current.readNext(onRead);
        if (current !== model || !$uiActivity.visible)
        {
            return null;
        }
        _publish(current);
        failure = null;
        return revision;
    }
    catch (error)
    {
        if (current === model && $uiActivity.visible)
        {
            failure = operationErrorText(
                operationFailure(error, "textReadFailed"),
                localization.locale,
                key => localization.text(key)
            );
            if (current.chunks.length > 0)
            {
                source = current.chunks.join("");
            }
        }
        return null;
    }
}
async function _catchUp(current: TextDocumentModel): Promise<void>
{
    while (current === model && !current.complete && $uiActivity.visible)
    {
        if (await _read() === null)
        {
            return;
        }
    }
}
$effect(() =>
{
    if (!linkFailure)
    {
        return;
    }
    const timer = setTimeout(() =>
    {
        linkFailure = null;
    }, 5000);
    return () => clearTimeout(timer);
});

function _setLinkFailure(error: string | null): void
{
    linkFailure = error;
}
</script>
<div
    class="markdown-body"
    data-source-loading={!failure && (!complete || source.length > 0 && nodes.length === 0) ? "true" : undefined}
>
    <MarkdownNodes
        {nodes}
        source={readSource}
        {viewport}
        {streaming}
        {scope}
        {onOpenLocalFile}
        onLinkFailure={_setLinkFailure}
    />
    {#if failure}
        <p class="markdown-error" role="status">{failure}</p>
        <Button
            variant="outline"
            disabled={streaming}
            onclick={() =>
            {
                failure = null;
            }}
        >{localization.text({ message: "action-retry" })}</Button>
    {/if}
    {#if linkFailure}
        <p class="markdown-error" role="status" title={linkFailure}>
            {localization.text({ message: "conversation-link-open-failed" })}
        </p>
    {/if}
</div>
<style>
.markdown-body { min-width: 0; overflow-wrap: anywhere; font-size: var(--font-row); line-height: 1.65; user-select: text; -webkit-user-select: text; }
.markdown-body :global(p) { margin: .65em 0; white-space: pre-wrap; }
.markdown-body :global(h1), .markdown-body :global(h2), .markdown-body :global(h3), .markdown-body :global(h4), .markdown-body :global(h5), .markdown-body :global(h6) { margin: 1.2em 0 .5em; line-height: 1.3; font-weight: 650; }
.markdown-body :global(h1) { font-size: 1.55em; }
.markdown-body :global(h2) { font-size: 1.3em; }
.markdown-body :global(h3) { font-size: 1.12em; }
.markdown-body :global(h4), .markdown-body :global(h5), .markdown-body :global(h6) { font-size: 1em; }
.markdown-body :global(ul), .markdown-body :global(ol) { margin: .65em 0; padding-inline-start: 1.6em; }
.markdown-body :global(li) { padding-inline-start: .2em; margin-block: .25em; }
.markdown-body :global(li:has(> input[type="checkbox"])) { list-style: none; margin-inline-start: -1.25em; }
.markdown-body :global(li > input[type="checkbox"]) { margin-inline-end: .45em; vertical-align: -0.1em; }
.markdown-body :global(blockquote) { margin: .8em 0; padding: .1em 1em; border-inline-start: 3px solid var(--border-subtle); color: var(--text-secondary); }
.markdown-body :global(a) { color: var(--accent); text-decoration: underline; text-decoration-thickness: 1px; text-decoration-color: color-mix(in srgb, currentColor 45%, transparent); text-underline-offset: .18em; cursor: pointer; transition: text-decoration-color var(--motion-control) var(--motion-ease); }
@media (hover: hover) and (pointer: fine) {
  .markdown-body :global(a:hover) { text-decoration-color: currentColor; }
}
.markdown-body :global(a:focus-visible) { text-decoration-color: currentColor; background: var(--surface-accent); border-radius: 3px; }
@media (prefers-reduced-motion: reduce) { .markdown-body :global(a) { transition: none; } }
:global(:root[data-ui-active="false"]) .markdown-body :global(a) { transition: none; }
.markdown-body :global(:not(pre) > code) { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; font-size: .88em; padding: .12em .3em; border-radius: 4px; background: var(--surface-hovered); }
.markdown-body :global(.table-scroll) { max-width: 100%; overflow-x: auto; margin-block: .9em; }
/* Preserve word widths in intrinsic column sizing; wide tables scroll in their wrapper. */
.markdown-body :global(table) { border-collapse: collapse; min-width: 50%; overflow-wrap: normal; word-break: normal; font-size: .94em; font-variant-numeric: tabular-nums; }
.markdown-body :global(table[data-weighted]) { width: 100%; }
.markdown-body :global(th), .markdown-body :global(td) { padding: .45em .8em; border-bottom: 1px solid var(--border-subtle); text-align: start; }
.markdown-body :global(td) { vertical-align: top; line-height: 1.5; }
.markdown-body :global(th[data-compact]), .markdown-body :global(td[data-compact]) { white-space: nowrap; }
.markdown-body :global(th) { font-weight: 600; line-height: 1.4; vertical-align: bottom; text-wrap: balance; background: var(--surface-hovered); }
.markdown-body :global(hr) { border: 0; border-top: 1px solid var(--border-subtle); margin-block: 1.2em; }
.markdown-body :global(> :first-child) { margin-top: 0; }
.markdown-body :global(> :last-child) { margin-bottom: 0; }
.markdown-error { color: var(--text-danger); font-size: var(--font-meta); }
</style>
