<script lang="ts">
import type { RootContent } from "hast";
import type {} from "mdast-util-to-hast";
import { markdownPlainText } from "../../markdown/plain-text";
import { markdownLink } from "../../markdown/url";
import { openExternalUrl } from "../../bridge/open-external";
import type { MarkdownLink } from "../../markdown/MarkdownLink";
import MarkdownNodes from "./MarkdownNodes.svelte";
import MarkdownImage from "./MarkdownImage.svelte";
import MarkdownFallback from "./MarkdownFallback.svelte";
import MarkdownCode from "./MarkdownCode.svelte";
import MarkdownTable from "./MarkdownTable.svelte";
const { nodes, viewport, streaming, scope, source = () => "", onLinkFailure, onOpenLocalFile }: {
    source?: () => string;
    nodes: RootContent[];
    viewport: HTMLElement | null;
    streaming: boolean;
    scope: string;
    onLinkFailure?: (error: string | null) => void;
    onOpenLocalFile?: (target: string) => Promise<void>;
} = $props();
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
async function _open(event: MouseEvent, link: MarkdownLink): Promise<void>
{
    event.preventDefault();
    try
    {
        if (link.kind === "local")
        {
            await onOpenLocalFile?.(link.target);
        }
        else
        {
            await openExternalUrl(link.href);
        }
        onLinkFailure?.(null);
    }
    catch (error)
    {
        onLinkFailure?.(_formatLinkError(error));
    }
}

function _auxOpen(event: MouseEvent, link: MarkdownLink): void
{
    event.preventDefault();
    if (event.button === 1)
    {
        void _open(event, link);
    }
}

function _formatLinkError(error: unknown): string
{
    if (error instanceof Error)
    {
        return error.message;
    }
    if (typeof error === "object" && error !== null)
    {
        const record = error as Record<string, unknown>;
        if (typeof record.detail === "string" && record.detail.length > 0)
        {
            return record.detail;
        }
        if (typeof record.code === "string" && record.code.length > 0)
        {
            return record.code;
        }
    }
    return String(error);
}

function _linkTitle(title: unknown, link: MarkdownLink): string | undefined
{
    if (title)
    {
        return String(title);
    }
    return link.kind === "local" ? link.displayPath : undefined;
}
</script>
{#each nodes as node, index (index)}
    <svelte:boundary>
        {#if node.type === "text" || node.type === "raw"}{node.value}{:else if node.type === "element"}
            {const properties = $derived(node.properties)}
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
                {const link = $derived(markdownLink(String(properties.href ?? "")))}
                {#if link}<a
                        href={link.href}
                        rel="noopener noreferrer"
                        title={_linkTitle(properties.title, link)}
                        data-link-kind={link.kind}
                        onclick={event => _open(event, link)}
                        onauxclick={event => _auxOpen(event, link)}
                    ><MarkdownNodes
                            nodes={node.children}
                            {source}
                            {viewport}
                            {streaming}
                            {scope}
                            {onLinkFailure}
                            {onOpenLocalFile}
                        /></a>{:else}<MarkdownNodes
                        nodes={node.children}
                        {source}
                        {viewport}
                        {streaming}
                        {scope}
                        {onLinkFailure}
                        {onOpenLocalFile}
                    />{/if}
            {:else if node.tagName === "table"}<MarkdownTable
                    {node}
                    {source}
                    {viewport}
                    {streaming}
                    {scope}
                    {onLinkFailure}
                    {onOpenLocalFile}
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
                        {onLinkFailure}
                        {onOpenLocalFile}
                    /></svelte:element>{:else}<MarkdownNodes
                    nodes={node.children}
                    {source}
                    {viewport}
                    {streaming}
                    {scope}
                    {onLinkFailure}
                    {onOpenLocalFile}
                />{/if}
        {/if}
        {#snippet failed(_error, reset)}
            <MarkdownFallback {node} source={source()} {reset} />
        {/snippet}
    </svelte:boundary>
{/each}
