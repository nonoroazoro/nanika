<script lang="ts">
import { onDestroy } from "svelte";
import { slide } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import TextPreview from "./TextPreview.svelte";
import { codeSource } from "../../markdown/code-source";
import Button from "../ui/Button.svelte";
import { copyText } from "../../bridge/copy-text";
import { localization } from "../../localization/state.svelte";
const { text, language, viewport, streaming, scope }: {
    text: string;
    language?: string;
    viewport: HTMLElement | null;
    streaming: boolean;
    scope: string;
} = $props();
const id = $props.id();
const source = $derived(codeSource(id, text));
let copied = $state<string | null>(null);
let failed = $state(false);
const motion = motionAvailability();
let resetCopy: ReturnType<typeof setTimeout> | undefined;
let disposed = false;
onDestroy(() =>
{
    disposed = true;
    clearTimeout(resetCopy);
});
async function _copy(): Promise<void>
{
    try
    {
        await copyText(Promise.resolve(text));
        if (disposed)
        {
            return;
        }
        copied = text;
        failed = false;
        clearTimeout(resetCopy);
        resetCopy = setTimeout(() =>
        {
            copied = null;
        }, 1500);
    }
    catch
    {
        failed = true;
    }
}
</script>
<div class="markdown-code">
    <div class="code-heading">
        <span>{language?.split(/\s/u)[0] ?? ""}</span>
        <Button
            class={copied === text ? "code-copy copied" : "code-copy"}
            onclick={_copy}
            aria-label={localization.text({ message: copied === text ? "conversation-code-copied" : "conversation-code-copy" })}
        >
            <span class="copy-label" aria-hidden="true">
                <span class={{ concealed: copied === text }}>{
                    localization.text({ message: "conversation-code-copy" })
                }</span>
                <span class={{ concealed: copied !== text }}>{
                    localization.text({ message: "conversation-code-copied" })
                }</span>
            </span>
        </Button>
    </div>
    <div class="code-content">
        <TextPreview
            eager
            content={{ kind: "text", value: source.chunks[0] ?? "", document: source.document, syntax_highlighting: true }}
            scope={`${scope}:markdown-code`}
            {viewport}
            busy={streaming}
            revision={Number(source.document.revision)}
            onRead={async request => ({
                documentId: request.documentId,
                revision: request.revision,
                index: request.index,
                value: source.chunks[request.index] ?? ""
            })}
        />
    </div>
    {#if failed}<p class="code-error" role="status" transition:slide={{ duration: $motion ? 140 : 0 }}>
            {localization.text({ message: "conversation-code-copy-failed" })}
        </p>{/if}
</div>
<style>
.markdown-code { overflow: hidden; margin-block: .9em; border-radius: 10px; background: var(--surface-hovered); min-width: 0; }
.code-heading :global(.code-copy) { height: 1.5rem; min-height: 1.5rem; padding: 0 var(--space-2); border-radius: var(--control-radius); font-size: var(--font-control); }
.code-heading :global(.code-copy.copied) { color: var(--text-success); }
.copy-label { display: grid; }
.copy-label > span { grid-area: 1 / 1; opacity: 1; transition: opacity var(--motion-enter) var(--motion-ease); }
.copy-label > .concealed { opacity: 0; }
:global(:root[data-ui-active="false"]) .copy-label > span { transition: none; }
@media (prefers-reduced-motion: reduce) { .copy-label > span { transition: none; } }
.code-heading { display: flex; align-items: center; justify-content: space-between; min-height: 2.25rem; padding: .25rem .65rem; color: var(--text-secondary); font-size: var(--font-meta); }
.code-content { margin: 0; padding: .75rem 1rem 1rem; overflow-x: auto; white-space: normal; font: .875rem/1.6 ui-monospace, SFMono-Regular, Consolas, monospace; tab-size: 4; }
.code-content :global(.text-document) { white-space: pre; overflow-wrap: normal; font-family: inherit; font-size: inherit; line-height: inherit; min-width: 100%; width: max-content; }
.code-content :global(.syntax-source-segment) { min-width: 100%; width: max-content; }
p { padding: .5rem 1rem; }
.code-error { margin: 0; color: var(--text-danger); font-size: var(--font-meta); }
</style>
