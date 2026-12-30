<script lang="ts">
import { localization } from "../../localization/state.svelte";
import LockKeyholeIcon from "../icons/LockKeyholeIcon.svelte";
import { duration } from "../motion/tokens";
import Button from "../ui/Button.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";

import type { ConversationInputSnapshot } from "../../generated/ConversationInputSnapshot";
import type { ConversationPermission } from "../../generated/ConversationPermission";
import type { TextPresentation } from "../../localization/TextPresentation";

let {
    permissions,
    authority,
    presentation,
    root,
    motionAvailable,
    height = $bindable(0),
    onSelectPermission
}: {
    permissions: readonly ConversationPermission[];
    authority: ConversationInputSnapshot | undefined;
    presentation: TextPresentation;
    root: HTMLElement | undefined;
    motionAvailable: boolean;
    height?: number;
    onSelectPermission: (permissionId: string, optionId: string) => void;
} = $props();
const permissionId = $props.id();

function _permissionTransition(
    _node: HTMLElement,
    _params: undefined,
    { direction }: { direction: "in" | "out" | "both"; }
): { duration: number; css?: (t: number) => string; }
{
    if (!root || !motionAvailable)
    {
        return { duration: 0 };
    }
    const enterMs = duration(root, "--motion-popup-enter") || 200;
    const exitMs = Math.max(90, duration(root, "--motion-exit") || 90);
    if (direction !== "out")
    {
        return {
            duration: enterMs,
            css: t =>
            {
                const eased = 1 - Math.pow(1 - t, 3);
                const offset = (1 - eased) * 10;
                const scale = 0.96 + 0.04 * eased;
                return `opacity: ${eased}; transform: translate3d(0, ${offset}px, 0) scale(${scale}); transform-origin: bottom center;`;
            }
        };
    }
    return {
        duration: exitMs,
        css: t =>
        {
            const eased = t * t;
            const offset = (1 - eased) * 6;
            const scale = 0.96 + 0.04 * eased;
            return `opacity: ${eased}; transform: translate3d(0, ${offset}px, 0) scale(${scale}); transform-origin: bottom center;`;
        }
    };
}
</script>

{#if permissions.length > 0}
    <div
        class={["permission-presence", permissions.length > 1 && "is-stacked"]}
        bind:clientHeight={height}
        transition:_permissionTransition
    >
        <div class="permissions">
            {#each permissions as permission, index (permission.id)}
                {const title = $derived(presentation.text(permission.description, localization.locale))}
                {const detail = $derived(permission.details)}
                <fieldset
                    class="permission-card"
                    aria-labelledby={`${permissionId}-${index}-title`}
                    aria-describedby={detail ? `${permissionId}-${index}-detail` : undefined}
                    disabled={!authority || authority.consumedPermissions.includes(permission.id)}
                >
                    <div class="permission-header">
                        <div class="permission-heading" id={`${permissionId}-${index}-title`}>
                            <LockKeyholeIcon size={15} /><span>{title}</span>
                        </div>
                    </div>
                    {#if detail}
                        <div class="permission-body">
                            <ScrollArea class="permission-detail-scroll">
                                <p class="permission-description" id={`${permissionId}-${index}-detail`}>{detail}</p>
                            </ScrollArea>
                        </div>
                    {/if}
                    <div class="permission-footer">
                        <div class="permission-options">
                            {#each permission.options as option (option.id)}
                                <Button
                                    variant="outline"
                                    feedback={false}
                                    pressFeedback={true}
                                    data-tone={option.tone}
                                    class="permission-option"
                                    onclick={() => onSelectPermission(permission.id, option.id)}
                                >
                                    {presentation.text(option.title, localization.locale)}
                                </Button>
                            {/each}
                        </div>
                    </div>
                </fieldset>
            {/each}
        </div>
    </div>
{/if}

<style>
.permission-presence { position: absolute; inset-inline: 0; bottom: calc(100% + var(--space-2)); z-index: var(--z-conversation-permissions, 12); display: flex; flex-direction: column; min-height: 0; max-height: var(--permission-max-height, 56vh); pointer-events: none; }
.permission-presence.is-stacked { overflow-y: auto; overscroll-behavior: contain; pointer-events: auto; }
.permissions { display: flex; flex-direction: column; min-height: 0; gap: .625rem; pointer-events: auto; }
.permission-card { display: flex; flex-direction: column; min-width: 0; min-height: 0; max-height: min(24rem, var(--permission-max-height, 56vh)); margin: 0; padding: 0; overflow-x: hidden; overflow-y: auto; overscroll-behavior: contain; border: 1px solid var(--border-permission); border-radius: 14px; background: var(--surface-permission); box-shadow: var(--shadow-permission); }
.permission-presence.is-stacked .permission-card { flex-shrink: 0; }
.permission-header { flex-shrink: 0; padding: .8rem .95rem .6rem; }
.permission-heading { display: flex; align-items: flex-start; gap: .5rem; color: var(--text-primary); font-size: var(--font-meta); font-weight: 600; line-height: 1.5; overflow-wrap: anywhere; }
.permission-heading :global(svg) { flex-shrink: 0; margin-top: .15rem; color: var(--text-secondary); }
.permission-body { flex: 1 1 auto; min-height: 3.25rem; display: flex; flex-direction: column; padding: 0 .95rem .65rem; }
.permission-body :global(.permission-detail-scroll) { flex: 0 1 auto; min-height: 0; border: 1px solid var(--border-subtle); border-radius: 9px; background: var(--surface-permission-detail); padding-inline-end: var(--scrollbar-size); }
.permission-body :global(.permission-detail-scroll > .scroll-viewport) { flex: 0 1 auto; min-height: 0; }
.permission-description { margin: 0; padding: .6rem 0 .6rem .75rem; color: var(--text-secondary); font-family: ui-monospace, "SFMono-Regular", Consolas, monospace; font-size: .75rem; line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
.permission-footer { flex-shrink: 0; padding: .6rem .95rem .75rem; border-top: 1px solid var(--border-subtle); background: var(--surface-permission); }
.permission-options { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 11.5rem), 1fr)); gap: .4rem; }
.permission-footer :global(button.permission-option) { display: block; width: 100%; min-width: 0; min-height: 2.125rem; padding: .45rem .7rem; text-align: start; font-size: var(--font-meta); line-height: 1.4; white-space: normal; overflow-wrap: anywhere; transition: background-color var(--motion-control) var(--motion-ease), border-color var(--motion-control) var(--motion-ease), color var(--motion-control) var(--motion-ease), transform var(--motion-enter) var(--motion-ease); }
.permission-footer :global(button.permission-option[data-tone="allow"]) { color: var(--permission-allow-fg); border-color: var(--permission-allow-border); background: var(--permission-allow-bg); font-weight: 550; }
.permission-footer :global(button.permission-option[data-tone="deny"]) { color: var(--permission-deny-fg); border-color: var(--permission-deny-border); background: var(--permission-deny-bg); font-weight: 550; }
.permission-footer :global(button.permission-option:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
.permission-footer :global(button.permission-option[data-tone="allow"]:focus-visible) { outline-color: var(--permission-allow-fg); }
.permission-footer :global(button.permission-option[data-tone="deny"]:focus-visible) { outline-color: var(--permission-deny-fg); }
@media (hover: hover) and (pointer: fine) {
  .permission-footer :global(button.permission-option[data-tone="allow"]:hover:not(:disabled, [aria-disabled="true"])) { background: var(--permission-allow-bg-hover); }
  .permission-footer :global(button.permission-option[data-tone="deny"]:hover:not(:disabled, [aria-disabled="true"])) { background: var(--permission-deny-bg-hover); }
  .permission-footer :global(button.permission-option[data-tone="neutral"]:hover:not(:disabled, [aria-disabled="true"])) { border-color: var(--control-border-hover); background: var(--control-surface-hover); }
}
.permission-footer :global(button.permission-option[data-tone="allow"]:active:not(:disabled, [aria-disabled="true"])) { background: var(--permission-allow-bg-active); }
.permission-footer :global(button.permission-option[data-tone="deny"]:active:not(:disabled, [aria-disabled="true"])) { background: var(--permission-deny-bg-active); }
.permission-footer :global(button.permission-option[data-tone="neutral"]:active:not(:disabled, [aria-disabled="true"])) { background: var(--control-surface-pressed); }
:global(:root[data-ui-active="false"]) .permission-footer :global(button.permission-option) {
  transition: none;
}
:global(:root[data-ui-active="false"]) .permission-footer :global(button.permission-option[data-tone="allow"]),
:global(:root[data-ui-active="false"]) .permission-footer :global(button.permission-option[data-tone="deny"]) {
  color: var(--control-foreground);
  border-color: var(--control-border);
  background: var(--control-surface);
}
:global(:root[data-ui-active="false"]) .permission-footer :global(button.permission-option:focus-visible) {
  outline: none;
}
@media (prefers-reduced-motion: reduce) {
  .permission-footer :global(button.permission-option) { transition: none; }
}
</style>
