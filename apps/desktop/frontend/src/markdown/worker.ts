import { MarkdownBlockCache } from "./MarkdownBlockCache";
import { parseMarkdown } from "./parse";
import { plainMarkdown } from "./plain-text";

const blocks = new MarkdownBlockCache();
self.onmessage = (
    event: MessageEvent<{ id: number; owner: number; source: string; streaming: boolean; } | { release: number; }>
) =>
{
    if ("release" in event.data)
    {
        blocks.release(event.data.release);
        return;
    }
    const { id, owner, source, streaming } = event.data;
    let nodes;
    try
    {
        nodes = parseMarkdown(source, streaming);
    }
    catch
    {
        nodes = plainMarkdown(source);
    }
    self.postMessage({ id, nodes: blocks.update(owner, nodes) });
};
