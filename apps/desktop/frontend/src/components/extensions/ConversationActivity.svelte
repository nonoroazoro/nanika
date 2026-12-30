<script lang="ts">
import { fade, scale } from "svelte/transition";
import { motionAvailability } from "../motion/policy";
import { localization } from "../../localization/state.svelte";
import Button from "../ui/Button.svelte";
import MorphIcon from "../icons/MorphIcon.svelte";
import { chevronDown, chevronRight } from "../icons/paths";

import type { Snippet } from "svelte";

const { durationMs, working = false, attention = false, hasDetails = true, expanded, onToggle, children }: {
    durationMs: number | null;
    working?: boolean;
    attention?: boolean;
    hasDetails?: boolean;
    expanded?: boolean;
    onToggle?: (open: boolean) => void;
    children?: Snippet;
} = $props();
const motion = motionAvailability();
const label = $derived.by(() =>
{
    if (working)
    {
        return localization.text({ message: "conversation-working-label" });
    }
    if (durationMs == null)
    {
        return localization.text({ message: "conversation-activity" });
    }
    return localization.text({ message: "conversation-worked-for", args: { seconds: Math.round(durationMs / 1000) } });
});
const id = $props.id();
// Manual toggles last until the execution state changes. Detail updates do not reopen it.
let open = $derived(expanded ?? (working || attention));
let mounted = $state(false);
$effect(() =>
{
    if (open && hasDetails)
    {
        mounted = true;
    }
    else if (!$motion)
    {
        mounted = false;
    }
});
</script>

<div class={["activity-details", { open: open && hasDetails }]}>
    <div class={["activity-header", { "working-indicator": working, animated: $motion }]}>
        {#if working}<span
                class="working-mark"
                aria-hidden="true"
                transition:scale={{ duration: $motion ? 140 : 0, start: 0.4 }}
            ></span>{/if}
        {#snippet title()}
            <span class={["activity-label", { "working-label": working }]} role={working ? "status" : undefined}>
                {#key label}<span transition:fade={{ duration: $motion ? 140 : 0 }}>{label}</span>{/key}
            </span>
        {/snippet}
        {#if hasDetails}
            <Button
                class="activity-summary"
                pressFeedback={false}
                aria-expanded={open}
                aria-controls={id}
                onclick={() =>
                {
                    open = !open;
                    onToggle?.(open);
                }}
            >
                {@render title()}
                <MorphIcon icon={open ? chevronDown : chevronRight} size={13} />
            </Button>
        {:else}<span class="activity-summary">{@render title()}</span>{/if}
    </div>
    <div
        id={id}
        class="activity-panel"
        aria-hidden={!open || !hasDetails}
        inert={!open || !hasDetails}
        ontransitionend={(event =>
        {
            if (event.target === event.currentTarget && event.propertyName === "grid-template-rows" && !open)
            {
                mounted = false;
            }
        })}
    >
        <div class="activity-clip">
            <div class="activity-content">{#if mounted}{@render children?.()}{/if}</div>
        </div>
    </div>
</div>

<style>
.activity-header { display: flex; align-items: center; gap: 0; min-height: 1.5rem; color: var(--text-secondary); font-size: var(--font-meta); }
.activity-label { display: grid; line-height: 1.5rem; }
.activity-label > span { grid-area: 1 / 1; }
.working-mark { position: relative; width: .5rem; height: .5rem; flex: 0 0 auto; margin-inline-end: .375rem; border-radius: 50%; background: var(--accent); }
.working-mark::before { content: ""; position: absolute; inset: -2px; border-radius: inherit; background: var(--accent); opacity: .06; }
.working-indicator .working-label { color: var(--text-secondary); animation: working-text-breathe 2s ease-in-out infinite; }
.working-mark { animation: working-dot-breathe 2s ease-in-out infinite; }
.working-mark::before { animation: working-halo-breathe 2s ease-in-out infinite; }
@keyframes working-text-breathe { 0%, 100% { opacity: .65; } 50% { opacity: 1; } }
@keyframes working-dot-breathe { 0%, 100% { opacity: .7; } 50% { opacity: 1; } }
@keyframes working-halo-breathe { 0%, 100% { opacity: .04; transform: scale(.9); } 50% { opacity: .09; transform: scale(1.05); } }
.activity-header:not(.animated) .working-mark, .activity-header:not(.animated) .working-mark::before, .activity-header:not(.animated) .working-label { animation-play-state: paused; }
@media (prefers-reduced-motion: reduce) { .working-mark, .working-mark::before, .working-indicator .working-label { animation: none; } }
.activity-details { min-width: 0; }
.activity-details :global(.activity-summary) { display: inline-flex; align-items: center; justify-content: flex-start; gap: .375rem; min-height: 1.5rem; padding: 0; border: 0; background: transparent; color: var(--text-secondary); font-size: var(--font-meta); font-weight: 400; }
@media (hover: hover) and (pointer: fine) {
  .activity-details :global(.activity-summary:hover) { background: transparent; color: var(--text-primary); }
}
.activity-details :global(.activity-summary:focus-visible) { background: transparent; color: var(--text-primary); }
.activity-panel { display: grid; grid-template-rows: 0fr; opacity: 0; transition: grid-template-rows var(--motion-selection) var(--motion-ease), opacity var(--motion-enter) var(--motion-ease); }
.open .activity-panel { grid-template-rows: 1fr; opacity: 1; }
.activity-clip { min-height: 0; overflow: hidden; }
.activity-content { display: flex; flex-direction: column; gap: .375rem; margin-top: .25rem; padding-inline-start: .75rem; border-inline-start: 1px solid var(--border-subtle); color: var(--text-secondary); }
:global(:root[data-ui-active="false"]) .activity-panel { transition: none; }
@media (prefers-reduced-motion: reduce) { .activity-panel { transition: none; } }
</style>
