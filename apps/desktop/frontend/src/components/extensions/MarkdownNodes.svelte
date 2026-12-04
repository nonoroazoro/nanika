<script lang="ts">
import type { RootContent } from "hast";
import type {} from "mdast-util-to-hast";
import { localization } from "../../localization/state.svelte";
import { markdownPlainText } from "../../markdown/plain-text";
import { markdownUrl } from "../../markdown/url";
import { openExternalUrl } from "../../bridge/open-external";
import MarkdownNodes from "./MarkdownNodes.svelte";
import MarkdownImage from "./MarkdownImage.svelte";
import MarkdownFallback from "./MarkdownFallback.svelte";
import MarkdownCode from "./MarkdownCode.svelte";
import MarkdownTable from "./MarkdownTable.svelte";
const { nodes, viewport, streaming, scope, source = () => "" }: {
    source?: () => string;
    nodes: RootContent[];
    viewport: HTMLElement | null;
    streaming: boolean;
    scope: string;
} = $props();
let linkFailure = $state<string | null>(null);
const tags = new Set([
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "strong",
    "em",
    "del",
    "blockquote",
    "ul",
    "ol",
    "li",
    "code",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "sup",
    "section"
]);
async function _open(event: MouseEvent, href: string): Promise<void>
{
    event.preventDefault();
    try
    {
        await openExternalUrl(href);
        linkFailure = null;
    }
    catch (error)
    {
        linkFailure = String(error);
    }
}

function _auxOpen(event: MouseEvent, href: string): void
{
    event.preventDefault();
    if (event.button === 1)
    {
        void _open(event, href);
    }
}
</script>
{#each nodes as node, index (index)}
    <svelte:boundary>
        {#if node.type === "text" || node.type === "raw"}{node.value}{:else if node.type === "element"}
            {@const properties = node.properties}
            {#if node.tagName === "pre"}<MarkdownCode
                    {viewport}
                    {streaming}
                    {scope}
                    text={markdownPlainText(node)}
                    language={node.children[0]?.type === "element"
                    ? String(node.children[0].properties.className ?? "").replace(/^language-/u, "")
                    : undefined}
                />{:else if node.tagName === "img"}<MarkdownImage
                    src={String(properties.src ?? "")}
                    alt={String(properties.alt ?? "")}
                    title={properties.title ? String(properties.title) : undefined}
                />{:else if node.tagName === "a"}
                {@const href = markdownUrl(String(properties.href ?? ""))}
                {#if href}<a
                        {href}
                        rel="noopener noreferrer"
                        title={properties.title ? String(properties.title) : undefined}
                        onclick={event => _open(event, href)}
                        onauxclick={event => _auxOpen(event, href)}
                    ><MarkdownNodes
                            nodes={node.children}
                            {source}
                            {viewport}
                            {streaming}
                            {scope}
                        /></a>{:else}<MarkdownNodes
                        nodes={node.children}
                        {source}
                        {viewport}
                        {streaming}
                        {scope}
                    />{/if}
            {:else if node.tagName === "table"}<MarkdownTable
                    {node}
                    {source}
                    {viewport}
                    {streaming}
                    {scope}
                />{:else if node.tagName === "input"}<input
                    type="checkbox"
                    checked={Boolean(properties.checked)}
                    disabled
                />{:else if node.tagName === "br"}<br />{:else if node.tagName === "hr"}<hr />{:else if tags.has(node.tagName)}<svelte:element
                    this={node.tagName}
                    {...(node.tagName === "ol" && typeof properties.start === "number" ? { start: properties.start } : {})}
                    style:text-align={node.tagName === "th" || node.tagName === "td" ? String(properties.align ?? "start") : undefined}
                ><MarkdownNodes
                        nodes={node.children}
                        {source}
                        {viewport}
                        {streaming}
                        {scope}
                    /></svelte:element>{:else}<MarkdownNodes
                    nodes={node.children}
                    {source}
                    {viewport}
                    {streaming}
                    {scope}
                />{/if}
        {/if}
        {#snippet failed(_error, reset)}
            <MarkdownFallback {node} source={source()} {reset} />
        {/snippet}
    </svelte:boundary>
{/each}
{#if linkFailure}<p class="link-error" role="status" title={linkFailure}>
        {localization.text({ message: "conversation-link-open-failed" })}
    </p>{/if}

<style>
.link-error { color: var(--text-danger); font-size: var(--font-meta); }
</style>
