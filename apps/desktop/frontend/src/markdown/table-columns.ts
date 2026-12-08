import type { Element, ElementContent } from "hast";

import { markdownPlainText } from "./plain-text";

import type { TableColumnLayout } from "./TableColumnLayout";

// Columns whose widest cell fits within ~14 narrow characters (or 7 CJK glyphs)
// are short labels/indices/statuses that should stay on one line instead of
// letting CSS table auto-layout squeeze them beneath adjacent prose columns.
const COMPACT_COLUMN_UNITS = 14;
const MAX_WEIGHT_UNITS = 160;
const MIN_WRAPPING_WIDTH_EM = 8.5;
const MAX_MIN_WIDTH_EM = 12;

/**
 * Compute per-column wrapping, minimum width, and sublinear proportional weights
 * so short CJK prose columns are not crushed beside much longer prose columns.
 * @param table Parsed HAST table element
 */
export function analyzeTableColumns(table: Element): TableColumnLayout[]
{
    const widths: number[] = [];
    for (const row of _tableRows(table))
    {
        let column = 0;
        for (const child of row.children)
        {
            if (!isTableCell(child))
            {
                continue;
            }
            const span = tableCellSpan(child);
            const cellWidth = span > 1 || _hasBlockMedia(child)
                ? Number.POSITIVE_INFINITY
                : _cellDisplayWidth(child);
            for (let offset = 0; offset < span; offset++)
            {
                const index = column + offset;
                const previous = widths[index] ?? 0;
                widths[index] = Math.max(previous, cellWidth);
            }
            column += span;
        }
    }
    if (widths.length <= 1)
    {
        return widths.map(() => ({ compact: false }));
    }

    const compactFlags = widths.map(width => width > 0 && width <= COMPACT_COLUMN_UNITS);
    const compactCount = compactFlags.filter(Boolean).length;
    const nonCompactCount = widths.length - compactCount;

    let reservedCompact = 0;
    for (let index = 0; index < widths.length; index++)
    {
        if (compactFlags[index])
        {
            reservedCompact += Math.min(18, Math.max(6, Math.round((widths[index] ?? 0) * 1.1)));
        }
    }
    const targetShare = compactCount === 0 ? 100 : Math.max(50, 100 - reservedCompact);

    const scores = widths.map((width, index) =>
    {
        if (compactFlags[index])
        {
            return 0;
        }
        const bounded = Number.isFinite(width)
            ? Math.min(Math.max(width, COMPACT_COLUMN_UNITS + 1), MAX_WEIGHT_UNITS)
            : MAX_WEIGHT_UNITS;
        return Math.sqrt(bounded);
    });
    const totalScore = scores.reduce((sum, score) => sum + score, 0);

    return widths.map((width, index) =>
    {
        if (compactFlags[index])
        {
            return { compact: true };
        }
        const minWidthEm = _wrappingMinWidthEm(width);
        const score = scores[index] ?? 0;
        const weightPercent = nonCompactCount >= 2 && totalScore > 0
            ? Math.round((score / totalScore) * targetShare * 10) / 10
            : undefined;
        return {
            compact: false,
            ...(minWidthEm !== undefined ? { minWidthEm } : {}),
            ...(weightPercent !== undefined ? { weightPercent } : {})
        };
    });
}

/**
 * Identify columns whose content is short enough to keep on a single line
 * without forcing adjacent prose columns to steal their natural width.
 * @param table Parsed HAST table element
 */
export function compactTableColumns(table: Element): boolean[]
{
    return analyzeTableColumns(table).map(column => column.compact);
}

/**
 * Check whether a HAST child node is a table header or data cell.
 * @param node Candidate child element
 */
export function isTableCell(node: ElementContent): node is Element
{
    return node.type === "element" && (node.tagName === "th" || node.tagName === "td");
}

/**
 * Read a valid positive column span from a table cell element.
 * @param cell Table header or data cell
 */
export function tableCellSpan(cell: Element): number
{
    const value = Number(cell.properties.colSpan ?? 1);
    return Number.isInteger(value) && value > 1 ? value : 1;
}

function _tableRows(table: Element): Element[]
{
    const rows: Element[] = [];
    for (const child of table.children)
    {
        if (child.type !== "element")
        {
            continue;
        }
        if (child.tagName === "tr")
        {
            rows.push(child);
        }
        else if (child.tagName === "thead" || child.tagName === "tbody" || child.tagName === "tfoot")
        {
            for (const row of child.children)
            {
                if (row.type === "element" && row.tagName === "tr")
                {
                    rows.push(row);
                }
            }
        }
    }
    return rows;
}

function _hasBlockMedia(cell: Element): boolean
{
    const stack: ElementContent[] = [...cell.children];
    while (stack.length)
    {
        const next = stack.pop();
        if (next?.type !== "element")
        {
            continue;
        }
        if (next.tagName === "img" || next.tagName === "pre")
        {
            return true;
        }
        stack.push(...next.children);
    }
    return false;
}

function _cellDisplayWidth(cell: Element): number
{
    const raw = markdownPlainText(cell);
    let widest = 0;
    for (const segment of raw.split("\n"))
    {
        const normalized = segment.trim().replace(/\s+/gu, " ");
        widest = Math.max(widest, _displayWidth(normalized));
    }
    return widest;
}

function _displayWidth(text: string): number
{
    let total = 0;
    for (const glyph of text)
    {
        const code = glyph.codePointAt(0) ?? 0;
        total += _isWideCodePoint(code) ? 2 : 1;
    }
    return total;
}

function _isWideCodePoint(code: number): boolean
{
    return (code >= 0x1100 && code <= 0x115F)
        || (code >= 0x2E80 && code <= 0x303E)
        || (code >= 0x3041 && code <= 0xA4CF)
        || (code >= 0xAC00 && code <= 0xD7A3)
        || (code >= 0xF900 && code <= 0xFAFF)
        || (code >= 0xFE10 && code <= 0xFE6F)
        || (code >= 0xFF01 && code <= 0xFF60)
        || (code >= 0xFFE0 && code <= 0xFFE6)
        || (code >= 0x1F300 && code <= 0x1FAFF)
        || (code >= 0x20000 && code <= 0x3FFFD);
}

function _wrappingMinWidthEm(width: number): number | undefined
{
    if (width === 0)
    {
        return undefined;
    }
    if (!Number.isFinite(width))
    {
        return MAX_MIN_WIDTH_EM;
    }
    return Math.round(Math.min(MAX_MIN_WIDTH_EM, Math.max(MIN_WRAPPING_WIDTH_EM, ((width * 0.5) + 1.6) * 0.7)) * 10)
        / 10;
}
