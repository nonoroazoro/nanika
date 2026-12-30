import { toHtml } from "hast-util-to-html";
import { describe, expect, it } from "vitest";

import { canonicalMarkdown } from "./canonical";
import commonmark from "./fixtures/commonmark-0.31.2.json";
import gfm from "./fixtures/gfm-0.29.json";
import { parseMarkdown } from "../../src/markdown/parse";
import { markdownPlainText } from "../../src/markdown/plain-text";

describe("CommonMark 0.31.2 official examples", () =>
{
    for (const example of commonmark)
    {
        it(`${example.example}: ${example.section}`, () =>
        {
            const actual = toHtml(
                { type: "root", children: parseMarkdown(example.markdown, false, "commonmark") },
                { allowDangerousHtml: true }
            );
            expect(canonicalMarkdown(actual)).toBe(canonicalMarkdown(example.html));
        });
    }
});
describe("GFM official extension examples", () =>
{
    for (const example of gfm.filter(row => row.section.includes("(extension)")))
    {
        it(`${example.example}: ${example.section}`, () =>
        {
            const nodes = parseMarkdown(example.markdown, false);
            if (example.section === "Disallowed Raw HTML (extension)")
            {
                // Nanika displays ALL raw HTML as text, including the GFM forbidden tags.
                expect(nodes.map(markdownPlainText).join("").replace(/\n+/gu, "\n")).toBe(
                    example.markdown.trimEnd().replace(/\n+/gu, "\n")
                );
                expect(
                    nodes.every(node => node.type !== "element" || !["title", "style", "xmp"].includes(node.tagName))
                ).toBe(true);
            }
            else
            {
                const actual = toHtml({ type: "root", children: nodes }, { allowDangerousHtml: true });
                expect(canonicalMarkdown(actual)).toBe(canonicalMarkdown(example.html));
            }
        });
    }
});
