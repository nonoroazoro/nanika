import { fromHtml } from "hast-util-from-html";

import type { Nodes } from "hast";

/**
 * Compare HTML structure, decoded text and attributes, not serializer formatting.
 * Preserve code whitespace and normalize only formatting-only block separators.
 * @param html Serialized specification or parser output
 */
export function canonicalMarkdown(html: string): string
{
    return JSON.stringify(_node(fromHtml(html.trim(), { fragment: true })));
}
function _node(node: Nodes, pre = false): unknown
{
    if (node.type === "text")
    {
        const value = pre ? node.value : node.value.replace(/[\t\r\n ]+/gu, " ");
        return value === " " && !pre ? null : value;
    }
    if (node.type === "comment")
    {
        return { comment: node.value };
    }
    if (node.type === "doctype")
    {
        return { doctype: true };
    }
    if (node.type === "raw")
    {
        return { raw: node.value };
    }
    const properties = node.type === "element" ? { ...node.properties } : {};
    // Semantic checkboxes are equivalent with or without presentation classes.
    if (node.type === "element" && ["ul", "ol", "li"].includes(node.tagName))
    {
        delete properties.className;
    }
    const ordered = Object.fromEntries(Object.entries(properties).sort(([a], [b]) => a.localeCompare(b)));
    return {
        tag: node.type === "element" ? node.tagName : "root",
        properties: ordered,
        children: node.children.map(child => _node(child, pre || (node.type === "element" && node.tagName === "pre")))
            .filter(child => child !== null)
    };
}
