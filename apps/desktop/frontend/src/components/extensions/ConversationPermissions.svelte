<script lang="ts">
import { slide } from "svelte/transition";

import { localization } from "../../localization/state.svelte";
import LockKeyholeIcon from "../icons/LockKeyholeIcon.svelte";
import { duration } from "../motion/tokens";
import Button from "../ui/Button.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";

import type { ConversationInputSnapshot } from "../../generated/ConversationInputSnapshot";
import type { ConversationPermission } from "../../generated/ConversationPermission";
import type { TextPresentation } from "../../localization/TextPresentation";

const {
    permissions,
    authority,
    presentation,
    root,
    motionAvailable,
    onSelectPermission
}: {
    permissions: readonly ConversationPermission[];
    authority: ConversationInputSnapshot | undefined;
    presentation: TextPresentation;
    root: HTMLElement | undefined;
    motionAvailable: boolean;
    onSelectPermission: (permissionId: string, optionId: string) => void;
} = $props();
const permissionId = $props.id();
</script>

{#if permissions.length > 0}
    <div
        class="permission-presence"
        transition:slide={{ duration: root && motionAvailable ? duration(root, "--motion-selection") : 0 }}
    >
        <ScrollArea class="permission-scroll">
            <div class="permissions">
                {#each permissions as permission, index (permission.id)}
                    {@const title = presentation.text(permission.description, localization.locale)}
                    {@const detail = permission.details}
                    <fieldset
                        aria-labelledby={`${permissionId}-${index}-title`}
                        aria-describedby={detail ? `${permissionId}-${index}-detail` : undefined}
                        disabled={!authority || authority.consumedPermissions.includes(permission.id)}
                    >
                        <div class="permission-heading" id={`${permissionId}-${index}-title`}>
                            <LockKeyholeIcon size={15} /><span>{title}</span>
                        </div>
                        {#if detail}
                            <p class="permission-description" id={`${permissionId}-${index}-detail`}>{detail}</p>
                        {/if}
                        <div class="permission-options">
                            {#each permission.options as option (option.id)}
                                <Button
                                    variant="outline"
                                    class="permission-option"
                                    onclick={() => onSelectPermission(permission.id, option.id)}
                                >
                                    {presentation.text(option.title, localization.locale)}
                                </Button>
                            {/each}
                        </div>
                    </fieldset>
                {/each}
            </div>
        </ScrollArea>
    </div>
{/if}

<style>
.permission-presence { min-height: 0; flex: 0 1 auto; }
.permission-presence :global(.permission-scroll) { flex: 0 1 auto; max-height: min(24rem, 48vh); }
.permissions { display: flex; flex-direction: column; min-height: 0; gap: .5rem; }
fieldset { flex-shrink: 0; min-width: 0; margin: 0; padding: .85rem; border: 1px solid var(--control-border); border-radius: 12px; background: var(--control-surface); }
.permission-heading { display: flex; align-items: flex-start; gap: .5rem; color: var(--text-primary); font-size: var(--font-meta); font-weight: 600; line-height: 1.5; overflow-wrap: anywhere; }
.permission-heading :global(svg) { flex-shrink: 0; margin-top: .15rem; color: var(--text-secondary); }
.permission-description { margin: .65rem 0 0; padding: .65rem .75rem; border: 1px solid var(--control-border); border-radius: 8px; color: var(--text-secondary); font-family: ui-monospace, "SFMono-Regular", Consolas, monospace; font-size: .75rem; line-height: 1.5; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
.permission-options { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); gap: .4rem; margin-top: .75rem; }
.permission-options :global(button.permission-option) { display: block; width: 100%; min-width: 0; min-height: 2.125rem; padding: .45rem .65rem; text-align: start; font-size: var(--font-meta); line-height: 1.4; white-space: normal; overflow-wrap: anywhere; }
</style>
