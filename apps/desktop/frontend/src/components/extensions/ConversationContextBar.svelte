<script lang="ts">
import { LinkPreview } from "bits-ui";
import { createAttachmentKey } from "svelte/attachments";
import { fade } from "svelte/transition";

import { localization } from "../../localization/state.svelte";
import InfoIcon from "../icons/InfoIcon.svelte";
import { duration } from "../motion/tokens";
import Button from "../ui/Button.svelte";
import CopyButton from "../ui/CopyButton.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import Select from "../ui/Select.svelte";
import { popupMotion } from "../ui/popup-motion";

import type { ConversationSelect } from "../../generated/ConversationSelect";
import type { ViewMetadata } from "../../generated/ViewMetadata";
import type { TextPresentation } from "../../localization/TextPresentation";

let {
    selects,
    metadata,
    presentation,
    active,
    root,
    motionAvailable,
    open = $bindable(false),
    onSelect
}: {
    selects: readonly ConversationSelect[];
    metadata: readonly ViewMetadata[];
    presentation: TextPresentation;
    active: boolean;
    root: HTMLElement | undefined;
    motionAvailable: boolean;
    open?: boolean;
    onSelect: (controlId: string, value: string) => void;
} = $props();
const popupKey = createAttachmentKey();
</script>

<div class="conversation-status-bar">
    <dl class="conversation-summary">
        {#each selects as select (select.id)}
            <div>
                <dt>{presentation.text(select.title, localization.locale)}</dt>
                <dd>
                    <Select
                        alignLabel
                        value={select.selectedValue}
                        label={presentation.text(select.title, localization.locale)}
                        options={select.options.map(option => ({
                            value: option.value,
                            label: presentation.text(option.title, localization.locale),
                            group: option.group ? presentation.text(option.group, localization.locale) : undefined
                        }))}
                        disabled={!select.enabled}
                        onChange={value => onSelect(select.id, value)}
                    />
                </dd>
            </div>
        {/each}
    </dl>
    {#if metadata.length}
        <span
            class="context-presence"
            transition:fade={{ duration: root && motionAvailable ? duration(root, "--motion-enter") : 0 }}
        >
            <LinkPreview.Root
                bind:open
                openDelay={350}
                closeDelay={150}
                ignoreNonKeyboardFocus
            >
                <LinkPreview.Trigger aria-label={localization.text({ message: "view-details" })}>
                    {#snippet child({ props })}
                        <Button
                            {...props}
                            class="context-details-trigger"
                            onclick={() =>
                            {
                                open = !open;
                            }}
                        >
                            <InfoIcon size={16} />
                        </Button>
                    {/snippet}
                </LinkPreview.Trigger>
                {#if active}
                    <LinkPreview.Portal>
                        <LinkPreview.Content
                            {...{ [popupKey]: popupMotion }}
                            class="popup-surface conversation-details"
                            aria-label={localization.text({ message: "view-details" })}
                            align="end"
                            sideOffset={6}
                            collisionPadding={12}
                            onEscapeKeydown={event => event.stopPropagation()}
                        >
                            <ScrollArea class="conversation-details-scroll">
                                <h2>{localization.text({ message: "view-details" })}</h2>
                                <dl class="conversation-context">
                                    {#each metadata as entry, index (index)}
                                        {@const value = presentation.text(entry.value, localization.locale)}
                                        {@const lines = value.split("\n").filter(line => line.trim())}
                                        <div>
                                            <dt>{presentation.text(entry.title, localization.locale)}</dt>
                                            <dd>
                                                {#if lines.length > 1}
                                                    <ul class="metadata-values">
                                                        {#each lines as line, lineIndex (lineIndex)}
                                                            <li>{line}</li>
                                                        {/each}
                                                    </ul>
                                                {:else}
                                                    {lines[0] ?? ""}
                                                {/if}
                                                {#if entry.copyable}
                                                    <CopyButton
                                                        read={async () => Promise.resolve(value)}
                                                        revision={value}
                                                    />
                                                {/if}
                                            </dd>
                                        </div>
                                    {/each}
                                </dl>
                            </ScrollArea>
                        </LinkPreview.Content>
                    </LinkPreview.Portal>
                {/if}
            </LinkPreview.Root>
        </span>
    {/if}
</div>

<style>
.context-presence { display: inline-flex; flex-shrink: 0; }
.conversation-status-bar { display: flex; align-items: center; gap: .5rem; min-width: 0; width: 100%; min-height: 1.75rem; }
.conversation-summary { min-width: 0; flex: 1; display: flex; align-items: center; gap: .5rem; margin: 0; color: var(--text-secondary); font-size: .75rem; }
.conversation-summary > div { display: flex; align-items: center; min-width: 0; max-width: 44ch; }
.conversation-summary > div:has(:global(.select-trigger)) { flex: 0 1 auto; min-width: 4.5rem; max-width: min(14rem, 100%); }
.conversation-summary > div:has(:global(.select-trigger)) dd { width: 100%; }
.conversation-summary :global(.select-trigger) { width: auto; max-width: 100%; height: 1.75rem; min-height: 1.75rem; padding: .15rem .4375rem; gap: .375rem; border-color: transparent; --control-surface: transparent; --control-surface-hover: var(--surface-hovered); --control-surface-pressed: var(--surface-hovered); font-size: inherit; color: var(--text-primary); }
.conversation-summary :global(.select-trigger[aria-expanded="true"]) { background: var(--surface-hovered); }
.conversation-summary dd { min-width: 0; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-summary dt { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; border: 0; }
.conversation-status-bar :global(.context-details-trigger) { display: grid; place-items: center; cursor: pointer; width: 1.75rem; height: 1.75rem; min-height: 1.75rem; padding: 0; flex-shrink: 0; border-radius: 50%; color: var(--text-secondary); }
:global(.conversation-details) { z-index: 20; width: min(28rem, calc(100vw - 24px)); display: flex; flex-direction: column; max-height: min(32rem, var(--bits-link-preview-content-available-height)); overflow: hidden; padding: 1rem; font-size: var(--font-meta); transform: translateY(0); transform-origin: var(--bits-link-preview-content-transform-origin); }
:global(.conversation-details[data-state="closed"]) { opacity: 0; transform: translateY(4px); }
:global(.conversation-details h2) { margin: 0 0 .85rem; color: var(--text-primary); font-size: var(--font-control); font-weight: 600; }
.conversation-context { display: flex; flex-direction: column; gap: .85rem; margin: 0; color: var(--text-secondary); }
.conversation-context > div { display: flex; flex-direction: column; gap: .25rem; min-width: 0; }
.conversation-context dd :global(.copy-button) { display: inline-flex; vertical-align: middle; margin-inline-start: .375rem; }
.metadata-values { display: flex; flex-direction: column; gap: .5rem; margin: 0; padding-inline-start: 1rem; list-style-type: disc; white-space: normal; }
.metadata-values li { padding-inline-start: .15rem; }
.metadata-values li::marker { color: var(--text-tertiary); font-size: .75em; }
.conversation-context dt { color: var(--text-tertiary); font-size: .7rem; }
.conversation-context dd { min-width: 0; margin: 0; color: var(--text-primary); line-height: 1.45; overflow-wrap: anywhere; white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
</style>
