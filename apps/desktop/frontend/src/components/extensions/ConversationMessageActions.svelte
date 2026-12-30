<script lang="ts">
import { fade } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import type { ConversationMessage } from "../../generated/ConversationMessage";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextRead } from "../../generated/TextRead";
import { localization } from "../../localization/state.svelte";
import CopyButton from "../ui/CopyButton.svelte";
const { message, onRead, copyPrefix = "" }: {
    message: ConversationMessage;
    onRead: (read: TextRead) => Promise<TextChunk>;
    copyPrefix?: string;
} = $props();
const motion = motionAvailability();
const date = $derived(message.details?.timestamp == null ? null : new Date(message.details.timestamp * 1000));
async function _read(): Promise<string>
{
    const document = message.document;
    const chunks: string[] = [];
    for (let index = 0; index < document.totalChunks; index++)
    {
        chunks.push((await onRead({ documentId: document.id, revision: document.revision, index })).value);
    }
    return [copyPrefix, chunks.join("")].filter(Boolean).join("\n\n");
}
</script>
<div class={["message-actions", { user: message.role === "user" }]}>
    {#if date}<time
            transition:fade={{ duration: $motion ? 140 : 0 }}
            datetime={date.toISOString()}
            title={date.toLocaleString(localization.locale)}
        >{date.toLocaleTimeString(localization.locale, { hour: "numeric", minute: "2-digit" })}</time>{/if}
    <CopyButton read={_read} revision={message.document.revision} />
</div>
<style>
.message-actions { display: flex; width: fit-content; max-width: 100%; align-items: center; gap: .375rem; margin-block-start: .375rem; min-height: 1.375rem; font-size: var(--font-meta); color: var(--text-tertiary); }
.message-actions.user { margin-inline-start: auto; justify-content: flex-start; }
time { white-space: nowrap; font-variant-numeric: tabular-nums; }
</style>
