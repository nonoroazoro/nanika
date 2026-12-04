import { describe, expect, it } from "vitest";

import commonmark from "./fixtures/commonmark-0.31.2.json";
import gfm from "./fixtures/gfm-0.29.json";
import { parseMarkdown } from "../../src/markdown/parse";
import { markdownPlainText, plainMarkdown } from "../../src/markdown/plain-text";

describe("Markdown stream boundaries", () =>
{
    const sources = [
        "**中文句号。**正文 *emphasis* ~~deleted~~",
        '[label](https://example.com?q=1&x=2 "title")',
        "![**image** `alt`](https://example.com/image.png)",
        "```ts\nconst value = `&amp;`;\n\n\n```\n\nDone",
        "> quote\n>\n> - nested\n>   1. ordered",
        "| Left | Right |\n| :--- | ---: |\n| a\\|b | **text** |",
        "[reference]\n\n[reference]: https://example.com",
        "- [x] task\n- [ ] pending\n\n\\*literal\\* &amp;amp;"
    ];
    for (const source of sources)
    {
        it(`accepts every truncation and restores the final source: ${source.slice(0, 40)}`, () =>
        {
            const expected = parseMarkdown(source, false);
            for (let offset = 0; offset <= source.length; offset++)
            {
                const prefix = source.slice(0, offset);
                expect(() => parseMarkdown(prefix, true)).not.toThrow();
                expect(parseMarkdown(prefix + source.slice(offset), false)).toEqual(expected);
            }
        });
    }
    it("accepts incomplete prefixes across every official example", () =>
    {
        for (const row of [...commonmark, ...gfm.filter(example => example.section.includes("(extension)"))])
        {
            for (const end of [1, Math.floor(row.markdown.length / 2), row.markdown.length - 1])
            {
                expect(() => parseMarkdown(row.markdown.slice(0, end), true), `Example ${row.example}`).not.toThrow();
            }
        }
    });
    it("preserves literal code, code trailing newlines, image alt text and parser-failure source", () =>
    {
        const nodes = parseMarkdown("`&amp;`\n\n```\nb\n\n\n```", false);
        expect(nodes.map(markdownPlainText).join("")).toBe("&amp;\nb\n\n\n");
        const image = parseMarkdown("![**bold** and `code`](https://example.com/a.png)", false);
        expect(image.map(markdownPlainText).join("")).toBe("bold and code");
        expect(plainMarkdown("# Unparsed\n\n**source").map(markdownPlainText).join("")).toBe("# Unparsed\n\n**source");
    });
});
