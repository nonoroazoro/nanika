<script lang="ts">
import { localization } from "../../localization/state.svelte";
import InfoIcon from "../icons/InfoIcon.svelte";
import Button from "../ui/Button.svelte";
import ConversationAttachment from "./ConversationAttachment.svelte";
import ConversationMessageActions from "./ConversationMessageActions.svelte";
import MarkdownBody from "./MarkdownBody.svelte";
import TextPreview from "./TextPreview.svelte";
import { isConversationActivity } from "./conversation-activity";

import type { ConversationTextSnapshot } from "../../bridge/ConversationTextSnapshot";
import type { ConversationMessage } from "../../generated/ConversationMessage";
import type { TextChunk } from "../../generated/TextChunk";
import type { TextRead } from "../../generated/TextRead";
import type { TextPresentation } from "../../localization/TextPresentation";

const {
    message,
    result,
    snapshot,
    presentation,
    streaming,
    highlighted,
    scope,
    viewport,
    revision,
    busy,
    onRead,
    onRetry,
    onOpenLocalFile
}: {
    message: ConversationMessage;
    result: TextChunk | Error | undefined;
    snapshot: ConversationTextSnapshot | undefined;
    presentation: TextPresentation;
    streaming: boolean;
    highlighted: boolean;
    scope: string;
    viewport: HTMLDivElement | null;
    revision: number;
    busy: boolean;
    onRead: (request: TextRead) => Promise<TextChunk>;
    onRetry: (messageId: string) => void;
    onOpenLocalFile?: (target: string) => Promise<void>;
} = $props();

const messagePresentation = $derived(
    presentation.extend([
        ...(message.label ? [{ value: message.label, maximum: 256 }] : []),
        ...(message.explanation ? [{ value: message.explanation, maximum: 2048 }] : []),
        ...(message.details?.summary ? [{ value: message.details.summary, maximum: 1024 }] : [])
    ])
);
const interrupted = $derived(Boolean(message.interrupted));
const showMessage = $derived(
    message.role !== "assistant" || message.document.utf16Length > 0
        || (message.details?.attachments.length ?? 0) > 0 || Boolean(message.details?.summary)
        || Boolean(snapshot?.chunk.value) || result instanceof Error
);
</script>

{#if showMessage}
    <article
        class:question-highlight={highlighted}
        data-message-id={message.id}
        tabindex="-1"
        data-role={message.role}
        data-severity={message.severity}
        role={message.role === "system" ? "status" : undefined}
        aria-label={localization.text({ message: `conversation-role-${message.role}` })}
    >
        {#if message.role === "system"}
            <div class="message-heading" aria-hidden="true">
                <InfoIcon size={14} strokeWidth={1.7} />
            </div>
        {/if}
        {#if message.label && (!isConversationActivity(message) || interrupted)
    && messagePresentation.text(message.label, localization.locale)
        !== localization.text({ message: `conversation-role-${message.role}` })}
            <p class="message-label">
                {messagePresentation.text(message.label, localization.locale)}
            </p>
        {/if}
        {#snippet body()}
            {#if snapshot && message.role === "assistant"}
                <MarkdownBody
                    document={snapshot.document}
                    value={snapshot.chunk.value}
                    {streaming}
                    {scope}
                    {viewport}
                    {revision}
                    {onRead}
                    {onOpenLocalFile}
                />
            {:else if snapshot}
                <TextPreview
                    eager
                    content={{
                        kind: "text",
                        value: snapshot.chunk.value,
                        document: snapshot.document,
                        syntax_highlighting: false
                    }}
                    {scope}
                    {viewport}
                    busy={busy || snapshot.document.revision !== message.document.revision}
                    {revision}
                    {onRead}
                />
            {:else if result instanceof Error}
                <p role="alert">{result.message}</p>
                <Button variant="outline" onclick={() => onRetry(message.id)}>
                    {localization.text({ message: "action-retry" })}
                </Button>
            {:else}
                <p role="status" data-source-loading="true">
                    {localization.text({ message: "view-loading-items" })}
                </p>
            {/if}
        {/snippet}
        {#if message.details?.summary && isConversationActivity(message)}
            <p
                class="activity-step"
                class:failed={message.severity === "error" || message.severity === "critical"}
            >
                {messagePresentation.text(message.details.summary, localization.locale)}
            </p>
        {:else if message.explanation}
            <p class="diagnostic-explanation">
                {messagePresentation.text(message.explanation, localization.locale)}
            </p>
            <div class="diagnostic-body">{@render body()}</div>
        {:else}
            <div class="message-body">{@render body()}</div>
        {/if}
        {#each message.details?.attachments ?? [] as attachment (attachment.source.id)}
            <ConversationAttachment {attachment} {onRead} />
        {/each}
        {#if message.role === "user" || message.role === "system"
    || (message.role === "assistant" && !isConversationActivity(message))}
            <ConversationMessageActions
                {message}
                copyPrefix={[
                    message.role === "system" && message.label
                        ? messagePresentation.text(message.label, localization.locale)
                        : "",
                    message.explanation ? messagePresentation.text(message.explanation, localization.locale) : ""
                ].filter(Boolean).join("\n\n")}
                {onRead}
            />
        {/if}
    </article>
{/if}

<style>
article { position: relative; min-width: 0; padding: .25rem 0; }
article:focus { outline: none; }
.activity-step { margin: 0; color: var(--text-secondary); font-size: var(--font-meta); line-height: 1.5; overflow-wrap: anywhere; }
.activity-step.failed { color: var(--text-danger); }
/* Keep the highlight above the bubble fill and below all selectable content. */
article[data-role="user"] > .message-body::after { content: ""; position: absolute; z-index: -1; inset: 0; border-radius: inherit; background: var(--surface-accent); pointer-events: none; opacity: 0; transition: opacity var(--motion-highlight-fade) var(--motion-menu-settle-ease); }
article[data-role="user"].question-highlight > .message-body::after { opacity: 1; transition-duration: var(--motion-enter); transition-timing-function: var(--motion-ease); }
:global(:root[data-ui-active="false"]) article[data-role="user"] > .message-body::after { transition: none; }
@media (prefers-reduced-motion: reduce) { article[data-role="user"] > .message-body::after { transition: none; } }
article[data-role="user"] { align-self: flex-end; box-sizing: border-box; width: fit-content; max-width: 85%; padding: 0; }
article[data-role="user"] > .message-body { position: relative; isolation: isolate; padding: .5rem .875rem; border-radius: 14px; background: var(--surface-hovered); }
article[data-role="system"] { padding-inline-start: 1.75rem; border-inline-start: 2px solid var(--border-subtle); color: var(--text-secondary); }
article[data-role="tool"] { color: var(--text-secondary); }
.message-heading { position: absolute; inset-inline-start: .25rem; top: .25rem; display: grid; place-items: center; width: 1.125rem; height: 1.125rem; color: var(--text-secondary); }
article[data-severity="error"], article[data-severity="critical"] { color: var(--text-danger); border-inline-start: 2px solid currentColor; }
article[data-severity="error"] .message-label, article[data-severity="critical"] .message-label,
article[data-severity="error"] .message-heading, article[data-severity="critical"] .message-heading,
article[data-severity="error"] :global(.text-document), article[data-severity="critical"] :global(.text-document) { color: var(--text-danger); }
.message-label { margin: 0 0 .35rem; color: var(--text-secondary); font-size: .75rem; line-height: 1.125rem; }
article[data-role="tool"] :global(.text-document) { font-family: ui-monospace, "SFMono-Regular", Consolas, monospace; font-size: var(--font-meta); }
p { overflow-wrap: anywhere; }
p[role="alert"] { margin: .5rem 1rem; font-size: var(--font-meta); color: var(--text-danger); }
.diagnostic-explanation { margin: 0; line-height: 1.6; }
.diagnostic-body { margin-block-start: var(--space-3); overflow-wrap: anywhere; }
</style>
