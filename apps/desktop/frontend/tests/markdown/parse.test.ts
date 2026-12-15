import { describe, expect, it } from "vitest";

import { codeSource } from "../../src/markdown/code-source";
import { parseMarkdown } from "../../src/markdown/parse";
import { markdownLink, markdownUrl } from "../../src/markdown/url";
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
    it("classifies safe external and local file links while rejecting unsafe targets", () =>
    {
        expect(markdownLink("https://example.com/path")).toEqual({
            kind: "external",
            href: "https://example.com/path"
        });
        expect(markdownLink("http://127.0.0.1:8080")).toEqual({
            kind: "external",
            href: "http://127.0.0.1:8080/"
        });
        expect(markdownLink("mailto:user@example.com")).toEqual({
            kind: "external",
            href: "mailto:user@example.com"
        });

        expect(markdownLink("file:///Users/Zoro/notes.md")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/notes.md",
            target: "file:///Users/Zoro/notes.md",
            displayPath: "/Users/Zoro/notes.md"
        });
        expect(markdownLink("file://localhost/Users/Zoro/notes.md#L10-L20")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/notes.md#L10-L20",
            target: "file:///Users/Zoro/notes.md#L10-L20",
            displayPath: "/Users/Zoro/notes.md#L10-L20"
        });
        expect(markdownLink("file:///Users/Zoro/%E4%B8%AD%E6%96%87%20%E7%AC%94%E8%AE%B0.md")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/%E4%B8%AD%E6%96%87%20%E7%AC%94%E8%AE%B0.md",
            target: "file:///Users/Zoro/%E4%B8%AD%E6%96%87%20%E7%AC%94%E8%AE%B0.md",
            displayPath: "/Users/Zoro/中文 笔记.md"
        });
        expect(markdownLink("/Users/Zoro/notes.md#L10-L20")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/notes.md#L10-L20",
            target: "/Users/Zoro/notes.md#L10-L20",
            displayPath: "/Users/Zoro/notes.md#L10-L20"
        });
        expect(markdownLink("/Users/Zoro/src/app.rs:42:10")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/src/app.rs%3A42%3A10",
            target: "/Users/Zoro/src/app.rs:42:10",
            displayPath: "/Users/Zoro/src/app.rs:42:10"
        });
        expect(markdownLink("/Users/Zoro/foo?bar.md")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/foo%3Fbar.md",
            target: "/Users/Zoro/foo?bar.md",
            displayPath: "/Users/Zoro/foo?bar.md"
        });
        expect(markdownLink("/Users/Zoro/100% done.pdf")).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/100%25%20done.pdf",
            target: "/Users/Zoro/100% done.pdf",
            displayPath: "/Users/Zoro/100% done.pdf"
        });
        expect(markdownLink("C:\\Users\\Zoro\\doc.md")).toEqual({
            kind: "local",
            href: "file:///C:/Users/Zoro/doc.md",
            target: "C:\\Users\\Zoro\\doc.md",
            displayPath: "C:/Users/Zoro/doc.md"
        });
        expect(markdownLink("C:/Users/Zoro/doc.md")).toEqual({
            kind: "local",
            href: "file:///C:/Users/Zoro/doc.md",
            target: "C:/Users/Zoro/doc.md",
            displayPath: "C:/Users/Zoro/doc.md"
        });

        for (
            const bad of [
                "",
                "/",
                "file://evil.example/share/a.md",
                "file://user:secret@localhost/Users/Zoro/a.md",
                "file:///Users/Zoro/work/../../etc/passwd",
                "file:///Users/Zoro/%2e%2e/etc/passwd",
                "/Users/Zoro/work/../../etc/passwd",
                "/Users/Zoro/work/..#L10",
                "/Users/Zoro/doc#../secret",
                "/Users/Zoro/proj#2/missing.md",
                "file:///C:/",
                "C:\\Users\\Zoro\\..\\..\\Windows\\win.ini",
                "C:\\Users\\Zoro\\..#L10",
                "/#L10",
                "C:\\#L10",
                "//evil.com/x",
                "\\\\server\\share\\x",
                "./a.md",
                "../a.md",
                "a.md",
                "#anchor",
                "javascript:alert(1)",
                "data:text/html,x",
                "streamdown:incomplete-link",
                "/Users/Zoro/\na.md"
            ]
        )
        {
            expect(markdownLink(bad)).toBeNull();
        }

        const parsed = parseMarkdown(
            "[poe2_1.0.0_patch_notes_zh.md](file:///Users/Zoro/poe2_1.0.0_patch_notes_zh.md)",
            false
        );
        const paragraph = parsed[0];
        expect(paragraph?.type).toBe("element");
        const linkNode = paragraph?.type === "element" ? paragraph.children[0] : undefined;
        expect(linkNode?.type).toBe("element");
        const href = linkNode?.type === "element" && typeof linkNode.properties.href === "string"
            ? linkNode.properties.href
            : "";
        expect(markdownLink(href)).toEqual({
            kind: "local",
            href: "file:///Users/Zoro/poe2_1.0.0_patch_notes_zh.md",
            target: "file:///Users/Zoro/poe2_1.0.0_patch_notes_zh.md",
            displayPath: "/Users/Zoro/poe2_1.0.0_patch_notes_zh.md"
        });
    });
});
