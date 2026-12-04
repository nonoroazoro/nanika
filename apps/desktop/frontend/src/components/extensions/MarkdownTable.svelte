<script lang="ts">
import type { Element } from "hast";
import { compactTableColumns, isTableCell, tableCellSpan } from "../../markdown/table-columns";
import MarkdownNodes from "./MarkdownNodes.svelte";

const { node, viewport, streaming, scope, source = () => "" }: {
    source?: () => string;
    node: Element;
    viewport: HTMLElement | null;
    streaming: boolean;
    scope: string;
} = $props();

const compact = $derived(compactTableColumns(node));

function _sections(table: Element): Element[]
{
    return table.children.filter((child): child is Element =>
        child.type === "element"
        && (child.tagName === "thead" || child.tagName === "tbody" || child.tagName === "tfoot" || child.tagName === "tr")
    );
}

function _rows(section: Element): Element[]
{
    return section.children.filter((child): child is Element => child.type === "element" && child.tagName === "tr");
}

function _cells(row: Element): Array<{ cell: Element; span: number; compact: boolean; }>
{
    const result: Array<{ cell: Element; span: number; compact: boolean; }> = [];
    let column = 0;
    for (const child of row.children)
    {
        if (!isTableCell(child))
        {
            continue;
        }
        const span = tableCellSpan(child);
        result.push({
            cell: child,
            span,
            compact: span === 1 && Boolean(compact[column])
        });
        column += span;
    }
    return result;
}
</script>

{#snippet renderRow(row: Element)}
    <tr>{#each _cells(row) as { cell, span, compact: isCompact }, cellIndex (cellIndex)}<svelte:element
                this={cell.tagName}
                {...(span > 1 ? { colspan: span } : {})}
                data-compact={isCompact ? "" : undefined}
                style:text-align={String(cell.properties.align ?? "start")}
            ><MarkdownNodes nodes={cell.children} {source} {viewport} {streaming} {scope} /></svelte:element>{/each}</tr>
{/snippet}

<div class="table-scroll">
    <table>
        {#each _sections(node) as section, sectionIndex (sectionIndex)}
            {#if section.tagName === "tr"}
                {@render renderRow(section)}
            {:else}
                <svelte:element this={section.tagName}>
                    {#each _rows(section) as row, rowIndex (rowIndex)}
                        {@render renderRow(row)}
                    {/each}
                </svelte:element>
            {/if}
        {/each}
    </table>
</div>
