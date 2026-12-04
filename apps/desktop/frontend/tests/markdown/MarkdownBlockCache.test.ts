import { expect, test } from "vitest";

import { MarkdownBlockCache } from "../../src/markdown/MarkdownBlockCache";
import { parseMarkdown } from "../../src/markdown/parse";

test("unchanged blocks are reused while late reference definitions remain authoritative", () =>
{
    const cache = new MarkdownBlockCache();
    const first = parseMarkdown("Stable paragraph.\n\n[link][target]", false);
    expect(cache.update(1, first)).toEqual(first);
    const second = parseMarkdown("Stable paragraph.\n\n[link][target]\n\n[target]: https://example.com", false);
    const delta = cache.update(1, second);
    expect(delta[0]).toBeNull();
    expect(delta.some(node => node !== null)).toBe(true);
    cache.release(1);
    expect(cache.update(1, second)).toEqual(second);
});
