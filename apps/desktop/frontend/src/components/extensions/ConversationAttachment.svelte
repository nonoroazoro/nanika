<script module lang="ts">
const MAX_ATTACHMENT_CACHE = 64;
// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Module cache is bounded LRU storage, not reactive state.
const attachmentCache = new Map<string, string>();

function _readCachedAttachment(key: string): string | undefined
{
    const hit = attachmentCache.get(key);
    if (hit !== undefined)
    {
        attachmentCache.delete(key);
        attachmentCache.set(key, hit);
    }
    return hit;
}

function _cacheAttachment(key: string, value: string): void
{
    if (attachmentCache.has(key))
    {
        attachmentCache.delete(key);
    }
    attachmentCache.set(key, value);
    if (attachmentCache.size > MAX_ATTACHMENT_CACHE)
    {
        const oldest = attachmentCache.keys().next().value;
        if (oldest !== undefined)
        {
            attachmentCache.delete(oldest);
        }
    }
}
</script>

<script lang="ts">
import { untrack } from "svelte";
import { MAX_CONVERSATION_ATTACHMENT_CHARS } from "../../generated/limits";
import { uiActivity } from "../../ui/activity";
import { markdownUrl } from "../../markdown/url";
import type { ConversationAttachment } from "../../generated/ConversationAttachment";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextRead } from "../../generated/TextRead";
import MessageImage from "./MessageImage.svelte";

const { attachment, onRead }: { attachment: ConversationAttachment; onRead: (read: TextRead) => Promise<TextChunk>; } =
    $props();
let source = $state("");
let failed = $state(false);
let loadedIdentity = "";
const identity = $derived(JSON.stringify([attachment.source.id, attachment.source.revision]));
$effect(() =>
{
    if (!$uiActivity.visible)
    {
        return;
    }
    const key = identity;
    if (loadedIdentity === key)
    {
        return;
    }
    const cached = _readCachedAttachment(key);
    if (cached !== undefined)
    {
        loadedIdentity = key;
        source = cached;
        failed = false;
        return;
    }
    // Publications may replace descriptor objects while their immutable identity stays the same.
    const document = untrack(() => attachment.source);
    const read = untrack(() => onRead);
    let disposed = false;
    source = "";
    failed = false;
    void (async () =>
    {
        try
        {
            if (document.utf16Length > MAX_CONVERSATION_ATTACHMENT_CHARS)
            {
                throw new Error("Invalid image source");
            }
            const chunks: string[] = [];
            for (let index = 0; index < document.totalChunks && !disposed; index++)
            {
                chunks.push((await read({ documentId: document.id, revision: document.revision, index })).value);
            }
            const value = chunks.join("");
            const allowed = /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/=]+$/.test(value)
                || markdownUrl(value, true) !== null;
            if (!allowed || value.length > MAX_CONVERSATION_ATTACHMENT_CHARS)
            {
                throw new Error("Invalid image source");
            }
            if (!disposed)
            {
                _cacheAttachment(key, value);
                loadedIdentity = key;
                source = value;
            }
        }
        catch
        {
            if (!disposed)
            {
                failed = true;
            }
        }
    })();
    return () =>
    {
        disposed = true;
    };
});
</script>
<div class="attachment">
    <MessageImage source={source || null} alt={attachment.label} unavailable={failed} />
</div>
<style>
.attachment { margin-block: .5rem; min-width: 0; max-width: 100%; color: var(--text-secondary); }
</style>
