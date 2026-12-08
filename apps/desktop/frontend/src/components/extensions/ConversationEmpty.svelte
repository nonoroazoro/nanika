<script lang="ts">
import { localization } from "../../localization/state.svelte";
import ArrowRightIcon from "../icons/ArrowRightIcon.svelte";
import MessageCircleIcon from "../icons/MessageCircleIcon.svelte";
import PlusIcon from "../icons/PlusIcon.svelte";
import Button from "../ui/Button.svelte";
import ActionSymbol from "./ActionSymbol.svelte";

import type { Action } from "../../generated/Action";
import type { ConversationView } from "../../generated/ConversationView";
import type { TextPresentation } from "../../localization/TextPresentation";

const {
    view,
    presentation,
    onInvokeAction
}: {
    view: ConversationView;
    presentation: TextPresentation;
    onInvokeAction: (action: Action) => void;
} = $props();
</script>

<div class="conversation-empty" class:setup={Boolean(view.setup)}>
    <span class="empty-mark"><MessageCircleIcon size={30} strokeWidth={1.4} /></span>
    <h2>
        {#if view.setup}{presentation.text(view.setup.title, localization.locale)}
        {:else}{localization.text({ message: "conversation-empty-title" })}{/if}
    </h2>
    {#if view.setup && !view.loading}<p>
            {presentation.text(view.setup.description, localization.locale)}
        </p>{/if}
    {#if view.setup}
        {@const primary = view.actions.find(action => action.id === view.setup?.primaryActionId)}
        <div class="setup-paths">
            {#if primary}<Button
                    class="setup-start"
                    variant="primary"
                    size="action"
                    disabled={!primary.enabled}
                    onclick={() => onInvokeAction(primary)}
                >
                    <PlusIcon size={16} />
                    <span class="setup-action-label">{presentation.text(primary.title, localization.locale)}</span>
                    <ArrowRightIcon size={16} />
                </Button>{/if}
            {#each view.setup.secondaryActionIds as id (id)}
                {@const action = view.actions.find(candidate => candidate.id === id)}
                {#if action}
                    <Button
                        class="setup-history"
                        variant="outline"
                        disabled={!action.enabled}
                        onclick={() => onInvokeAction(action)}
                    >
                        {#if action.icon}<ActionSymbol name={action.icon} plain />{/if}
                        <span class="setup-action-label">{presentation.text(action.title, localization.locale)}</span>
                        <ArrowRightIcon size={16} />
                    </Button>
                {/if}
            {/each}
        </div>
    {/if}
</div>

<style>
.conversation-empty { display: flex; flex-direction: column; align-items: center; text-align: center; max-width: 22rem; margin: 1.5rem auto; }
.empty-mark { display: grid; place-items: center; width: 3.5rem; height: 3.5rem; border: 1px solid var(--border-subtle); border-radius: 16px; color: var(--text-secondary); background: var(--control-surface); margin-bottom: 1rem; }
.conversation-empty h2 { margin: 0; font-size: 1rem; font-weight: 600; }
.conversation-empty p { margin: .5rem 0 0; font-size: var(--font-meta); line-height: 1.6; color: var(--text-secondary); }
.setup-paths { display: flex; flex-direction: column; gap: .75rem; width: 100%; margin-top: 1.25rem; }
.conversation-empty :global(button.setup-history) { display: flex; width: 100%; min-height: 3.25rem; gap: .75rem; padding: .875rem 1rem; border-radius: 12px; text-align: start; --control-surface: var(--surface-accent); --control-surface-hover: color-mix(in srgb, var(--surface-accent), var(--accent) 7%); --control-surface-pressed: color-mix(in srgb, var(--surface-accent), var(--accent) 13%); --control-foreground: var(--accent); --control-border: transparent; --control-border-hover: transparent; }
.setup-action-label { flex: 1; }
.conversation-empty :global(button.setup-start) { display: flex; width: 100%; min-height: 3.25rem; gap: .75rem; padding: .875rem 1rem; border-radius: 12px; text-align: start; }
</style>
