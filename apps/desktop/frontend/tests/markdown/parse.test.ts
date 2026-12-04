import { describe, expect, it } from "vitest";

import { codeSource } from "../../src/markdown/code-source";
import { parseMarkdown } from "../../src/markdown/parse";
import { markdownUrl } from "../../src/markdown/url";
import { TextDocumentModel } from "../../src/text/TextDocumentModel";

describe("message Markdown", () =>
{
    it("repairs presentation while preserving completed-source semantics", () =>
    {
        const source = "Hello **中文";
        expect(JSON.stringify(parseMarkdown(source, true))).toContain('"tagName":"strong"');
        expect(JSON.stringify(parseMarkdown(source, false))).not.toContain('"tagName":"strong"');
        expect(source).toBe("Hello **中文");
    });
    it("renders CJK emphasis beside punctuation without changing code or escaped markers", () =>
    {
        for (
            const source of [
                "**装备依赖。**把暗金拿掉。",
                "**中文「标点」**后续",
                "**日本語。**続き",
                "**한국어(괄호)**다음"
            ]
        )
        {
            for (const streaming of [false, true])
            {
                expect(JSON.stringify(parseMarkdown(source, streaming))).toContain('"tagName":"strong"');
            }
        }
        expect(JSON.stringify(parseMarkdown("`**装备依赖。**后续`", false))).not.toContain('"tagName":"strong"');
        expect(JSON.stringify(parseMarkdown(String.raw`\*\*literal stars\*\*`, false))).not.toContain(
            '"tagName":"strong"'
        );
    });
    it("parses a code fence spanning transport chunks as one block", () =>
    {
        const source = `\`\`\`ts\n${"const value = 1;\n".repeat(1600)}\`\`\`\n\nDone`;
        const tokens = parseMarkdown(source, false);
        expect(tokens[0]).toMatchObject({ type: "element", tagName: "pre" });
        expect(tokens.filter(token => token.type === "element" && token.tagName === "pre")).toHaveLength(1);
        expect(tokens.at(-1)).toMatchObject({ type: "element", tagName: "p" });
    });
    it("retains raw HTML as tokens rather than executing or silently dropping it", () =>
    {
        expect(parseMarkdown("<script>alert(1)</script>", false)[0]?.type).toBe("raw");
    });
    it("resolves references after later definitions arrive", () =>
    {
        expect(JSON.stringify(parseMarkdown("[hello][ref]\n\n[ref]: https://example.com", false))).toContain(
            '"tagName":"a"'
        );
    });
    it("blocks local files, script targets and incomplete-link sentinels", () =>
    {
        for (
            const url of [
                "javascript:alert(1)",
                "data:image/svg+xml,x",
                "file:///tmp/a.png",
                "/tmp/a.png",
                "streamdown:incomplete-link",
                "https://user:secret@example.com",
                "ht\ntps://example.com"
            ]
        )
        {
            expect(markdownUrl(url)).toBeNull();
        }
        expect(markdownUrl("https://example.com/image.png", true)).toBe("https://example.com/image.png");
        expect(markdownUrl("mailto:user@example.com", true)).toBeNull();
        expect(markdownUrl("mailto:user@example.com")).toBe("mailto:user@example.com");
    });
    it("adapts astral code text to the existing immutable text contract", async () =>
    {
        const text = "😀\n".repeat(18000);
        const source = codeSource("code", text);
        const model = new TextDocumentModel(source.document, source.chunks[0] ?? "");
        while (!model.complete)
        {
            await model.readNext(async request => ({ ...request, value: source.chunks[request.index] ?? "" }));
        }
        expect(model.chunks.join("")).toBe(text);
    });
});
