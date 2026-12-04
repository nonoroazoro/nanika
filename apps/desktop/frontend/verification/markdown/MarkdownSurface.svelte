<script lang="ts">
import type { RootContent } from "hast";
import MarkdownNodes from "../../src/components/extensions/MarkdownNodes.svelte";
import coverage from "./coverage.md?raw";
import TextPreview from "../../src/components/extensions/TextPreview.svelte";
import MarkdownBody from "../../src/components/extensions/MarkdownBody.svelte";
import { codeSource } from "../../src/markdown/code-source";
let viewport = $state<HTMLElement | null>(null);
let text = $state(coverage.replaceAll("__ASSET_ORIGIN__", location.origin));
let streaming = $state(false);
let plain = $state(false);
let faultNodes = $state.raw<RootContent[] | null>(null);
const source = $derived(codeSource("markdown-verification", text));
Object.assign(window, {
    testMarkdownFailure: (fail: boolean) =>
    {
        faultNodes = [
            { type: "text", value: "BEFORE_FAILURE" },
            fail
                ? {
                    type: "element",
                    tagName: "img",
                    children: [],
                    properties: {
                        get src(): string
                        {
                            throw new Error("Injected renderer failure");
                        }
                    },
                    position: { start: { line: 1, column: 1, offset: 0 }, end: { line: 1, column: 16, offset: 15 } }
                }
                : { type: "text", value: "RECOVERED_NODE" },
            { type: "text", value: "AFTER_FAILURE" }
        ];
    },
    setMarkdownMode: (value: boolean) =>
    {
        plain = value;
    },
    setMarkdown: (next: string, active = false) =>
    {
        faultNodes = null;
        text = next;
        streaming = active;
    },
    appendMarkdown: (next: string) =>
    {
        text += next;
        streaming = true;
    }
});
</script>
<div class="fixture-scroll" bind:this={viewport}>
    {#if faultNodes}
        <MarkdownNodes
            nodes={faultNodes}
            source={() => "FAILED_RAW_TEXT"}
            {viewport}
            streaming={false}
            scope="fault-test"
        />
    {:else if plain}
        <TextPreview
            content={{
                kind: "text",
                document: source.document,
                value: source.chunks[0] ?? "",
                syntax_highlighting: false
            }}
            scope="markdown-verification-plain"
            {viewport}
            busy={streaming}
            revision={Number(source.document.revision)}
            onRead={async request => ({ ...request, value: source.chunks[request.index] ?? "" })}
        />
    {:else}
        <MarkdownBody
            document={source.document}
            value={source.chunks[0] ?? ""}
            {streaming}
            scope="markdown-verification"
            {viewport}
            revision={Number(source.document.revision)}
            onRead={async request => ({ ...request, value: source.chunks[request.index] ?? "" })}
        />
    {/if}
</div>
<style>
.fixture-scroll { height: 100vh; overflow-y: auto; padding: 2rem; max-width: 800px; margin: auto; }
</style>
