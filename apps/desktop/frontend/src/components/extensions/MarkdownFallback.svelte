<script lang="ts">
import { untrack } from "svelte";
import type { RootContent } from "hast";
import { markdownPlainText } from "../../markdown/plain-text";
const { node, source, reset }: { node: RootContent; source: string; reset: () => void; } = $props();
const failedNode = untrack(() => node);
const text = $derived(
    node.position?.start.offset !== undefined && node.position.end.offset !== undefined && source
        ? source.slice(node.position.start.offset, node.position.end.offset)
        : markdownPlainText(node)
);
$effect(() =>
{
    // Retry only when new content arrives, never loop on the same failing node.
    if (node !== failedNode)
    {
        untrack(reset);
    }
});
</script>
<span class="markdown-fallback">{text}</span>
<style>
.markdown-fallback { white-space: pre-wrap; }
</style>
