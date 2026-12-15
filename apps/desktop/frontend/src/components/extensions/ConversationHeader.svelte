<script lang="ts">
import { localization } from "../../localization/state.svelte";
import { isCompositionKey } from "../../ui/keyboard";
import MessageCircleIcon from "../icons/MessageCircleIcon.svelte";
import PencilIcon from "../icons/PencilIcon.svelte";
import BackButton from "../ui/BackButton.svelte";
import Button from "../ui/Button.svelte";
import ScanProgress from "../ui/ScanProgress.svelte";
import ActionSymbol from "./ActionSymbol.svelte";
import ViewItemIcon from "./ViewItemIcon.svelte";

import type { Action } from "../../generated/Action";
import type { ConversationView } from "../../generated/ConversationView";
import type { TextPresentation } from "../../localization/TextPresentation";

let {
    view,
    presentation,
    extensionId = "",
    resourceOrigin = "",
    actions,
    renaming,
    renameDraft,
    renameButton = $bindable(),
    height = $bindable(0),
    onBack,
    onToggleRename,
    onEditRename,
    onComposeRename,
    onSubmitRename,
    onInvokeAction
}: {
    view: ConversationView;
    presentation: TextPresentation;
    extensionId?: string;
    resourceOrigin?: string;
    actions: Action[];
    renaming: boolean;
    renameDraft: string;
    renameButton?: HTMLButtonElement;
    height?: number;
    onBack: () => void;
    onToggleRename: () => void;
    onEditRename: (value: string) => void;
    onComposeRename: (active: boolean) => void;
    onSubmitRename: () => void;
    onInvokeAction: (action: Action) => void;
} = $props();
</script>

<header bind:clientHeight={height}>
    <BackButton onclick={onBack} />
    <span class="conversation-mark" aria-hidden="true">
        <ViewItemIcon icon={view.icon} {extensionId} {resourceOrigin}>
            {#snippet fallback()}<MessageCircleIcon size={18} strokeWidth={1.7} />{/snippet}
        </ViewItemIcon>
    </span>
    {#if renaming && view.rename}
        {@const control = view.rename}
        <form
            class="rename-row title-editor"
            onsubmit={event =>
            {
                event.preventDefault();
                if (renameDraft.trim())
                {
                    onSubmitRename();
                }
            }}
        >
            <span class="title-mirror" aria-hidden="true">{renameDraft || " "}</span>
            <input
                aria-label={presentation.text(control.placeholder, localization.locale)}
                value={renameDraft}
                maxlength={control.maxChars}
                oninput={event =>
                {
                    onEditRename(event.currentTarget.value);
                }}
                onkeydown={event =>
                {
                    if (event.key === "Enter" && (isCompositionKey(event) || event.repeat))
                    {
                        event.preventDefault();
                    }
                }}
                oncompositionstart={() => onComposeRename(true)}
                oncompositionend={() => onComposeRename(false)}
            />
        </form>
    {:else}
        <h1>{presentation.text(view.title, localization.locale)}</h1>
    {/if}
    {#if view.rename && !view.setup}
        <Button
            bind:ref={renameButton}
            class="icon-button rename-toggle"
            onclick={onToggleRename}
            aria-label={localization.text({ message: "conversation-edit-title" })}
            title={localization.text({ message: "conversation-edit-title" })}
            aria-expanded={renaming}
        >
            <PencilIcon size={15} />
        </Button>
    {/if}
    <div class="conversation-actions">
        {#if !view.setup}
            {#each actions as action (action.id)}
                <Button
                    class="icon-button text-action"
                    disabled={!action.enabled}
                    onclick={() => onInvokeAction(action)}
                    title={presentation.text(action.title, localization.locale)}
                    aria-label={presentation.text(action.title, localization.locale)}
                >
                    {#if action.icon}<ActionSymbol name={action.icon} plain />{/if}
                    {presentation.text(action.title, localization.locale)}
                </Button>
            {/each}
        {/if}
    </div>
    <ScanProgress label={view.loading ? presentation.text(view.loading, localization.locale) : null} />
</header>

<style>
header { position: relative; flex-shrink: 0; display: flex; align-items: center; gap: var(--space-2); box-sizing: border-box; height: var(--search-height); padding: 0 var(--space-5) 0 var(--collection-icon-inset); border-bottom: 1px solid var(--border-subtle); }
header :global(.icon-button) { display: inline-flex; align-items: center; justify-content: center; width: 1.875rem; height: 1.875rem; min-height: 0; line-height: 1; padding: 0; flex-shrink: 0; border-radius: var(--control-radius); color: var(--text-secondary); }
@media (min-width: 760px) { header { padding-inline-end: var(--conversation-inset); } .conversation-actions :global(button:last-child) { padding-inline-end: 0; } }
header :global(svg) { display: block; }
header :global(.text-action) { width: auto; padding-inline: .5rem; gap: var(--space-2); font-size: var(--font-meta); line-height: 1; }
.conversation-mark { --icon-size: 1.125rem; display: grid; place-items: center; width: 1.875rem; height: 1.875rem; border-radius: 8px; color: var(--accent); background: var(--control-surface); flex-shrink: 0; }
h1 { min-width: 0; max-width: min(28rem, 40vw); margin: 0; font-size: var(--font-row); line-height: 2rem; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-actions { display: flex; align-items: center; gap: var(--space-1); margin-inline-start: auto; padding-inline-start: var(--space-2); }
.title-editor { position: relative; min-width: 0; flex: 0 1 auto; width: max-content; max-width: min(28rem, 40vw); height: 2rem; margin: 0; }
.title-mirror { display: block; min-width: 2ch; overflow: hidden; visibility: hidden; white-space: pre; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
.title-editor input { position: absolute; inset: 0; min-width: 0; width: 100%; box-sizing: border-box; height: 2rem; padding: 0; color: var(--text-primary); background: transparent; border: 0; box-shadow: inset 0 -1px var(--accent); border-radius: 0; outline: none; font: inherit; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
@media (max-width: 480px) { .conversation-mark { display: none; } }
</style>
