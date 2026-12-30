<script lang="ts">
import { onMount, untrack } from "svelte";
import { slide } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import { ComposerEditor } from "./ComposerEditor";
import ScrollArea from "../ui/ScrollArea.svelte";
import Button from "../ui/Button.svelte";
import MorphIcon from "../icons/MorphIcon.svelte";
import { arrowUp, paperclip, stopSquare } from "../icons/paths";
import { isCompositionKey } from "../../ui/keyboard";
import { localization } from "../../localization/state.svelte";
import { operationErrorText, operationFailure } from "../../localization/operation-errors";

import type { Snippet } from "svelte";
import type { ComposerPart } from "./ComposerPart";

let {
    parts,
    placeholder,
    sendLabel,
    sendEnabled = true,
    stopLabel = "",
    canStop = false,
    maxChars,
    context,
    editor = $bindable(),
    onChange,
    onSubmit,
    onStop,
    onKeyDown,
    onCompose,
    onPickFiles,
    onListenDrop,
    onInsertFiles,
    attachmentError = "",
    onAttachmentError
}: {
    parts: ComposerPart[];
    placeholder: string;
    sendLabel: string;
    sendEnabled?: boolean;
    stopLabel?: string;
    canStop?: boolean;
    maxChars: number;
    context?: Snippet;
    editor?: ComposerEditor;
    onChange: (parts: ComposerPart[]) => void;
    onSubmit: () => void;
    onStop?: () => void;
    onKeyDown?: (event: KeyboardEvent) => void;
    onCompose?: (active: boolean) => void;
    onPickFiles: () => Promise<Extract<ComposerPart, { kind: "file"; }>[]>;
    onInsertFiles: (files: Array<Extract<ComposerPart, { kind: "file"; }>>, insert?: () => void) => void;
    attachmentError?: string;
    onAttachmentError: (error: string) => void;
    onListenDrop?: (
        receive: (drop: {
            files?: Array<Extract<ComposerPart, { kind: "file"; }>>;
            error?: string;
            x: number;
            y: number;
        }) => void
    ) => () => void;
} = $props();
const motionAvailable = motionAvailability();
const actionIconSpring = { stiffness: 320, damping: 28 };
let input: HTMLDivElement;
let form: HTMLFormElement;
let failure = $state("");
let mounted = false;
const empty = $derived(!parts.some(part => part.kind === "file" || part.text.length));
const characterCount = $derived(
    parts.reduce((count, part) => count + Array.from(part.kind === "text" ? part.text : part.name).length, 0)
);
const oversized = $derived(characterCount > maxChars);
const hasInput = $derived(parts.some(part => part.kind === "file" || Boolean(part.text.trim())));
const canSend = $derived(sendEnabled && !oversized && hasInput);
const showStop = $derived(canStop && Boolean(onStop) && !canSend);
onMount(() =>
{
    mounted = true;
    const compose = onCompose;
    const instance = new ComposerEditor(input, onChange, error =>
    {
        failure = error.message;
    }, event =>
    {
        onKeyDown?.(event);
        if (event.defaultPrevented || isCompositionKey(event) || instance.composing)
        {
            return;
        }
        if (event.key === "Enter" && (event.metaKey || event.ctrlKey))
        {
            event.preventDefault();
            instance.insertLineBreak();
            return;
        }
        if (event.key === "Enter" && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey)
        {
            event.preventDefault();
            if (!event.repeat)
            {
                // Enter submits or steers only when sendable and never triggers Stop.
                if (canSend)
                {
                    onSubmit();
                }
            }
        }
    });
    const removeAttachment = (event: MouseEvent): void =>
    {
        const remove = (event.target as Element).closest<HTMLButtonElement>("[data-remove-attachment]");
        if (remove?.dataset.removeAttachment)
        {
            instance.remove(remove.dataset.removeAttachment);
        }
    };
    form.addEventListener("click", removeAttachment);
    editor = instance;
    instance.setParts(untrack(() => parts));
    const disposeDrop = onListenDrop?.(drop =>
    {
        const rect = form.getBoundingClientRect();
        if (
            document.visibilityState !== "visible" || drop.x < rect.left || drop.x > rect.right || drop.y < rect.top
            || drop.y > rect.bottom
        )
        {
            return;
        }
        if (drop.error)
        {
            failure = "";
            onAttachmentError(drop.error);
            return;
        }
        if (drop.files?.length)
        {
            instance.selectPoint(drop.x, drop.y);
            void _insertFiles(() => Promise.resolve(drop.files!));
        }
    });
    return () =>
    {
        form.removeEventListener("click", removeAttachment);
        disposeDrop?.();
        mounted = false;
        compose?.(false);
        instance.destroy();
        if (editor === instance)
        {
            editor = undefined;
        }
    };
});
$effect(() =>
{
    const value = parts;
    untrack(() => editor?.setParts(value));
});

async function _insertFiles(read: typeof onPickFiles): Promise<void>
{
    const instance = editor;
    const insert = instance?.insertion();
    const apply = onInsertFiles;
    const report = onAttachmentError;
    failure = "";
    report("");
    try
    {
        const files = (await read()).map(file => ({ ...file, id: crypto.randomUUID() }));
        apply(files, mounted && editor === instance && insert ? () => insert(files) : undefined);
        if (mounted && editor === instance && files.length)
        {
            instance?.focus();
        }
    }
    catch (error)
    {
        report(
            operationErrorText(
                operationFailure(error, "viewInteractionUnavailable"),
                localization.locale,
                value => localization.text(value)
            )
        );
    }
}
</script>

<form
    bind:this={form}
    class="composer-row"
    onsubmit={event =>
    {
        event.preventDefault();
        // Form submission only sends or steers when sendable and never triggers Stop.
        if (canSend)
        {
            onSubmit();
        }
    }}
    onpointerdown={event =>
    {
        if ((event.target as Element).closest("[data-remove-attachment]"))
        {
            event.preventDefault();
            return;
        }
        const target = event.target as Element;
        const toolbarSpace = target.closest(".composer-toolbar")
            && !target.closest("button, input, select, textarea, a, [role=combobox], [contenteditable=true]");
        if (target === event.currentTarget || toolbarSpace)
        {
            event.preventDefault();
            editor?.focus();
        }
    }}
>
    <ScrollArea class="composer-scroll">
        <div class="composer-input-wrap">
            <span class={["composer-placeholder", { concealed: !empty }]} aria-hidden="true">{placeholder}</span>
            <div
                bind:this={input}
                class="composer-input"
                data-composer
                contenteditable="true"
                role="textbox"
                aria-label={placeholder}
                aria-multiline="true"
                aria-invalid={oversized || undefined}
                oncompositionstart={() => onCompose?.(true)}
                oncompositionend={() => onCompose?.(false)}
            >
            </div>
        </div>
    </ScrollArea>
    {#if failure || attachmentError}<p
            class="composer-error"
            role="alert"
            transition:slide={{ duration: $motionAvailable ? 140 : 0 }}
        >
            {failure || attachmentError}
        </p>{/if}
    {#if oversized}<p class="composer-error" role="status" transition:slide={{ duration: $motionAvailable ? 140 : 0 }}>
            {characterCount} / {maxChars}
        </p>{/if}
    <div class="composer-toolbar">
        <div class="composer-context">{@render context?.()}</div>
        <div class="composer-actions">
            <Button
                class="composer-attach"
                aria-label={localization.text({ message: "composer-attach-files" })}
                onclick={() => _insertFiles(onPickFiles)}
            >
                <MorphIcon icon={paperclip} size={16} strokeWidth={1.7} />
            </Button>
            <Button
                variant="ghost"
                type={showStop ? "button" : "submit"}
                class={showStop ? "stop-button" : "send-button"}
                data-composer-action={showStop ? "stop" : "send"}
                feedback={false}
                pressFeedback={true}
                aria-label={showStop ? stopLabel : sendLabel}
                aria-keyshortcuts={showStop ? undefined : "Enter"}
                title={showStop ? stopLabel : sendLabel}
                disabled={!showStop && !canSend}
                onclick={showStop
                ? () =>
                {
                    onStop?.();
                }
                : undefined}
            >
                <span class={["composer-action-icon", { muted: !showStop && !canSend }]}>
                    <MorphIcon
                        icon={showStop ? stopSquare : arrowUp}
                        size={16}
                        strokeWidth={1.85}
                        spring={actionIconSpring}
                    />
                </span>
            </Button>
        </div>
    </div>
</form>

<style>
.composer-row { position: relative; display: flex; flex-direction: column; min-width: 0; gap: .75rem; padding: .75rem; border: 1px solid color-mix(in srgb, var(--control-border) 88%, transparent); border-radius: var(--composer-radius, 18px); background: color-mix(in srgb, var(--surface-popup) 62%, var(--surface-window)); box-shadow: inset 0 1px 2px rgb(0 0 0 / 2.5%), 0 1px 2px rgb(0 0 0 / 2%); transition: background-color 240ms cubic-bezier(0.23, 1, 0.32, 1), border-color 240ms cubic-bezier(0.23, 1, 0.32, 1); }
.composer-row::after { content: ""; position: absolute; inset: -1px; border-radius: inherit; pointer-events: none; opacity: 0; box-shadow: 0 10px 28px -8px rgb(0 0 0 / 12%), 0 2px 6px -1px rgb(0 0 0 / 5%), 0 0 0 3px color-mix(in srgb, var(--accent) 7%, transparent); transition: opacity 240ms cubic-bezier(0.23, 1, 0.32, 1); }
@media (hover: hover) and (pointer: fine) {
  .composer-row:hover:not(:focus-within) { background: color-mix(in srgb, var(--surface-popup) 32%, var(--surface-window)); border-color: color-mix(in srgb, var(--text-primary) 12%, var(--control-border)); }
}
.composer-row:focus-within { background: #ffffff; border-color: color-mix(in srgb, var(--text-primary) 16%, var(--control-border)); transition-duration: 200ms; transition-timing-function: cubic-bezier(0.23, 1, 0.32, 1); }
.composer-row:focus-within::after { opacity: 1; transition-duration: 200ms; transition-timing-function: cubic-bezier(0.23, 1, 0.32, 1); }
@media (prefers-color-scheme: dark) {
  .composer-row { border-color: rgb(255 255 255 / 7%); background: color-mix(in srgb, #000 18%, var(--surface-window)); box-shadow: inset 0 1px 2px rgb(0 0 0 / 22%); }
  .composer-row::after { box-shadow: 0 12px 32px -8px rgb(0 0 0 / 52%), 0 2px 8px -2px rgb(0 0 0 / 30%), 0 0 0 3px color-mix(in srgb, var(--accent) 12%, transparent), inset 0 1px 0 rgb(255 255 255 / 10%); }
  @media (hover: hover) and (pointer: fine) {
    .composer-row:hover:not(:focus-within) { background: color-mix(in srgb, #000 8%, var(--surface-window)); border-color: rgb(255 255 255 / 11%); }
  }
  .composer-row:focus-within { background: color-mix(in srgb, var(--surface-popup) 82%, var(--surface-raised)); border-color: rgb(255 255 255 / 15%); }
}
:global(:root[data-ui-active="false"]) .composer-row:focus-within { background: color-mix(in srgb, var(--surface-popup) 62%, var(--surface-window)); border-color: color-mix(in srgb, var(--control-border) 88%, transparent); }
@media (prefers-color-scheme: dark) {
  :global(:root[data-ui-active="false"]) .composer-row:focus-within { background: color-mix(in srgb, #000 18%, var(--surface-window)); border-color: rgb(255 255 255 / 7%); }
}
:global(:root[data-ui-active="false"]) .composer-row:focus-within::after { opacity: 0; }
.composer-row :global(.composer-scroll) { max-height: min(9rem, 28vh); min-height: 2.5rem; }
.composer-input-wrap { position: relative; margin-inline-start: .5rem; }
.composer-input { min-height: 2.5rem; outline: none; white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--font-row); line-height: 1.7; color: var(--text-primary); caret-color: var(--accent); user-select: text; -webkit-user-select: text; }
.composer-input :global(p) { margin: 0; }
.composer-input :global(.composer-attachment) { animation: attachment-enter var(--motion-enter) var(--motion-ease); display: inline-flex; align-items: center; max-width: min(18rem, 100%); vertical-align: baseline; padding: 0 .3rem; line-height: 1.35; border-radius: 5px; background: var(--surface-hovered); color: var(--text-secondary); box-decoration-break: clone; -webkit-box-decoration-break: clone; white-space: nowrap; font-size: .9em; }
.composer-input :global(.composer-attachment > span) { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.composer-input :global(.composer-attachment button) { display: inline-grid; place-items: center; width: 1em; height: 1em; min-height: 0; flex-shrink: 0; border: 0; padding: 0 .1rem; margin-left: .25rem; color: var(--text-tertiary); background: transparent; cursor: pointer; font: inherit; transition: color var(--motion-control) var(--motion-ease), transform var(--motion-control) var(--motion-ease); }
.composer-input :global(.composer-attachment button:active) { transform: scale(.92); }
@media (hover: hover) and (pointer: fine) {
  .composer-input :global(.composer-attachment button:hover) { color: var(--text-primary); }
}
@keyframes attachment-enter { from { opacity: 0; transform: translateY(2px); } to { opacity: 1; transform: none; } }
:global(:root[data-ui-active="false"]) .composer-input :global(.composer-attachment) { animation: none; }
@media (prefers-reduced-motion: reduce) { .composer-input :global(.composer-attachment) { animation: none; } .composer-input :global(.composer-attachment button) { transition: none; } }
.composer-placeholder { opacity: .64; transition: opacity 240ms cubic-bezier(0.23, 1, 0.32, 1); position: absolute; inset: 0 auto auto 0; pointer-events: none; line-height: 1.7; font-size: var(--font-row); color: var(--text-tertiary); }
.composer-row:focus-within .composer-placeholder:not(.concealed) { opacity: .94; transition-duration: 200ms; transition-timing-function: cubic-bezier(0.23, 1, 0.32, 1); }
:global(:root[data-ui-active="false"]) .composer-row:focus-within .composer-placeholder:not(.concealed) { opacity: .64; }
.composer-placeholder.concealed { opacity: 0; transition: none; }
.composer-toolbar { display: flex; align-items: center; gap: .375rem; min-width: 0; }
.composer-context { flex: 1; min-width: 0; opacity: .68; transition: opacity 240ms cubic-bezier(0.23, 1, 0.32, 1); }
.composer-actions { display: flex; align-items: center; gap: .375rem; flex-shrink: 0; }
.composer-actions :global(button) { display: grid; place-items: center; width: 1.75rem; height: 1.75rem; min-height: 1.75rem; padding: 0; border-radius: 50%; }
.composer-actions :global(.composer-attach) { color: var(--text-secondary); opacity: .68; transition: opacity 240ms cubic-bezier(0.23, 1, 0.32, 1); }
.composer-row:focus-within .composer-context, .composer-row:focus-within .composer-actions :global(.composer-attach) { opacity: 1; transition-duration: 200ms; transition-timing-function: cubic-bezier(0.23, 1, 0.32, 1); }
:global(:root[data-ui-active="false"]) .composer-row:focus-within .composer-context, :global(:root[data-ui-active="false"]) .composer-row:focus-within .composer-actions :global(.composer-attach) { opacity: .68; }
.composer-actions :global(.stop-button), .composer-actions :global(.send-button) { opacity: 1; border: 0; background-color: var(--text-primary); background-image: linear-gradient(180deg, rgb(255 255 255 / 16%) 0%, rgb(255 255 255 / 0%) 52%, rgb(0 0 0 / 14%) 100%); color: var(--surface-window); box-shadow: 0 1px 2px rgb(0 0 0 / 24%), 0 4px 10px -2px rgb(0 0 0 / 18%), inset 0 1px .5px rgb(255 255 255 / 26%), inset 0 -1px .5px rgb(0 0 0 / 24%); transition: background-color 150ms ease, color 150ms ease, transform var(--motion-enter) var(--motion-ease); }
.composer-actions :global(.stop-button) { box-shadow: 0 0 0 3px color-mix(in srgb, var(--text-primary) 12%, transparent), 0 1px 2px rgb(0 0 0 / 24%), 0 4px 10px -2px rgb(0 0 0 / 18%), inset 0 1px .5px rgb(255 255 255 / 26%), inset 0 -1px .5px rgb(0 0 0 / 24%); }
@media (prefers-color-scheme: dark) {
  .composer-actions :global(.stop-button), .composer-actions :global(.send-button) { background-image: linear-gradient(180deg, rgb(255 255 255 / 32%) 0%, rgb(255 255 255 / 0%) 55%, rgb(0 0 0 / 10%) 100%); box-shadow: 0 1px 2px rgb(0 0 0 / 42%), 0 4px 10px -2px rgb(0 0 0 / 34%), inset 0 1px .5px rgb(255 255 255 / 70%), inset 0 -1px .5px rgb(0 0 0 / 18%); }
  .composer-actions :global(.stop-button) { box-shadow: 0 0 0 3px color-mix(in srgb, var(--text-primary) 16%, transparent), 0 1px 2px rgb(0 0 0 / 42%), 0 4px 10px -2px rgb(0 0 0 / 34%), inset 0 1px .5px rgb(255 255 255 / 70%), inset 0 -1px .5px rgb(0 0 0 / 18%); }
}
@media (hover: hover) and (pointer: fine) {
  .composer-actions :global(.send-button:hover:not(:disabled)) { background-color: color-mix(in srgb, var(--text-primary) 86%, var(--surface-window)); box-shadow: 0 2px 4px rgb(0 0 0 / 26%), 0 6px 12px -2px rgb(0 0 0 / 20%), inset 0 1px .5px rgb(255 255 255 / 30%), inset 0 -1px .5px rgb(0 0 0 / 24%); }
  .composer-actions :global(.stop-button:hover:not(:disabled)) { background-color: color-mix(in srgb, var(--text-primary) 86%, var(--surface-window)); box-shadow: 0 0 0 3px color-mix(in srgb, var(--text-primary) 18%, transparent), 0 2px 4px rgb(0 0 0 / 26%), 0 6px 12px -2px rgb(0 0 0 / 20%), inset 0 1px .5px rgb(255 255 255 / 30%), inset 0 -1px .5px rgb(0 0 0 / 24%); }
}
.composer-actions :global(.stop-button:active:not(:disabled)), .composer-actions :global(.send-button:active:not(:disabled)) { box-shadow: 0 1px 1px rgb(0 0 0 / 22%), inset 0 1px 1px rgb(0 0 0 / 18%); }
.composer-actions :global(.send-button:disabled) { opacity: 1; background-color: color-mix(in srgb, var(--text-tertiary) 60%, var(--surface-window)); background-image: none; color: var(--surface-window); box-shadow: inset 0 1px 1.5px rgb(0 0 0 / 8%); cursor: default; }
.composer-action-icon { display: grid; place-items: center; opacity: 1; transition: opacity 150ms ease; }
.composer-action-icon.muted { opacity: .72; }
:global(:root[data-ui-active="false"]) .composer-actions :global(.send-button:not(:disabled)), :global(:root[data-ui-active="false"]) .composer-actions :global(.stop-button) { background-color: var(--control-inactive-fill); background-image: none; color: var(--surface-window); box-shadow: none; }
/* Each property has one animation owner; native transitions reverse from the rendered frame. */
:global(:root[data-ui-active="false"]) .composer-placeholder, :global(:root[data-ui-active="false"]) .composer-context, :global(:root[data-ui-active="false"]) .composer-actions :global(.composer-attach), :global(:root[data-ui-active="false"]) .composer-row, :global(:root[data-ui-active="false"]) .composer-row::after, :global(:root[data-ui-active="false"]) .composer-actions :global(.send-button), :global(:root[data-ui-active="false"]) .composer-actions :global(.stop-button), :global(:root[data-ui-active="false"]) .composer-action-icon { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .composer-placeholder, .composer-context, .composer-actions :global(.composer-attach), .composer-row, .composer-row::after, .composer-actions :global(.send-button), .composer-actions :global(.stop-button) { transition: none; }
  .composer-action-icon, .composer-action-icon.muted { transform: none; transition: none; }
}
.composer-error { margin: 0; color: var(--text-danger); font-size: var(--font-meta); }
</style>
