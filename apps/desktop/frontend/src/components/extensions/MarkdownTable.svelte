<script lang="ts">
import type { Element } from "hast";
import type { TableColumnLayout } from "../../markdown/TableColumnLayout";
import { analyzeTableColumns, isTableCell, tableCellSpan } from "../../markdown/table-columns";
import MarkdownNodes from "./MarkdownNodes.svelte";

const { node, viewport, streaming, scope, source = () => "", onLinkFailure, onOpenLocalFile }: {
    source?: () => string;
    node: Element;
    viewport: HTMLElement | null;
    streaming: boolean;
    scope: string;
    onLinkFailure?: (error: string | null) => void;
    onOpenLocalFile?: (target: string) => Promise<void>;
} = $props();

const columns = $derived(analyzeTableColumns(node));
const weighted = $derived(columns.some(column => column.weightPercent !== undefined));

function _sections(table: Element): Element[]
{
    return table.children.filter((child): child is Element =>
        child.type === "element"
        && (child.tagName === "thead" || child.tagName === "tbody" || child.tagName === "tfoot"
            || child.tagName === "tr")
    );
}

function _rows(section: Element): Element[]
{
    return section.children.filter((child): child is Element => child.type === "element" && child.tagName === "tr");
}

function _cells(row: Element): Array<{ cell: Element; span: number; layout: TableColumnLayout | undefined; }>
{
    const result: Array<{ cell: Element; span: number; layout: TableColumnLayout | undefined; }> = [];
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
            layout: span === 1 ? columns[column] : undefined
        });
        column += span;
    }
    return result;
}
</script>

{#snippet renderRow(row: Element)}
    <tr>
        {#each _cells(row) as { cell, span, layout }, cellIndex (cellIndex)}<svelte:element
                this={cell.tagName}
                {...(span > 1 ? { colspan: span } : {})}
                data-compact={layout?.compact ? "" : undefined}
                style:min-width={layout?.minWidthEm !== undefined ? `${layout.minWidthEm}em` : undefined}
                style:text-align={String(cell.properties.align ?? "start")}
            ><MarkdownNodes
                    nodes={cell.children}
                    {source}
                    {viewport}
                    {streaming}
                    {scope}
                    {onOpenLocalFile}
                    {onLinkFailure}
                /></svelte:element>{/each}
    </tr>
{/snippet}

<div class="table-scroll">
    <table data-weighted={weighted ? "" : undefined}>
        {#if weighted}
            <colgroup>
                {#each columns as column, columnIndex (columnIndex)}
                    <col style:width={column.weightPercent !== undefined ? `${column.weightPercent}%` : undefined} />
                {/each}
            </colgroup>
        {/if}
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
