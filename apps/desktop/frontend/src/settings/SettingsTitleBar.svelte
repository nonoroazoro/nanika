<script lang="ts">
import { localization } from "../localization/state.svelte";
import { createAttachmentKey } from "svelte/attachments";
import { styleMotion } from "../components/motion/style";
import Button from "../components/ui/Button.svelte";
import MorphIcon from "../components/icons/MorphIcon.svelte";

import type { SettingsWindowAction } from "../generated/SettingsWindowAction";

const motionKey = createAttachmentKey();
// Preserve the Windows caption geometry in Morphicons' 24-unit view box.
const maximizeIcon = "M4.5 4.5h15v15h-15Z";
const restoreIcon = "M7.5 7.5V4.5h12v12h-3M4.5 7.5h12v12h-12Z";
const captionFeedback = styleMotion({
    properties: ["color"],
    duration: "--caption-feedback-duration",
    ease: "ease-out",
    requireFocus: false
});
const captionFill = styleMotion({
    properties: ["opacity"],
    scope: "button",
    duration: "--caption-feedback-duration",
    ease: "ease-out",
    requireFocus: false
});

const { maximized, onAction }: {
    maximized: boolean;
    onAction: (action: SettingsWindowAction) => void;
} = $props();

function _drag(event: MouseEvent): void
{
    if (event.button === 0 && event.detail === 1)
    {
        onAction({ kind: "drag" });
    }
}
</script>

<header class="titlebar">
    <div
        class="drag-region"
        role="presentation"
        onmousedown={_drag}
        ondblclick={() => onAction({ kind: "toggleMaximize" })}
    >
        <span>{localization.text({ message: "settings-title" })}</span>
    </div>
    <div class="window-controls" role="group" aria-label={localization.text({ message: "window-controls" })}>
        <Button
            feedback={false}
            {...{ [motionKey]: captionFeedback }}
            aria-label={localization.text({ message: "window-minimize" })}
            onclick={() => onAction({ kind: "minimize" })}
        >
            <span class="caption-fill" aria-hidden="true" {@attach captionFill}></span>
            <MorphIcon icon="M4.5 12h15" size={16} strokeWidth={1.8} />
        </Button>
        <Button
            feedback={false}
            {...{ [motionKey]: captionFeedback }}
            aria-label={localization.text({ message: maximized ? "window-restore" : "window-maximize" })}
            class="maximize-window"
            onclick={() => onAction({ kind: "toggleMaximize" })}
        >
            <span class="caption-fill" aria-hidden="true" {@attach captionFill}></span>
            <MorphIcon icon={maximized ? restoreIcon : maximizeIcon} size={16} strokeWidth={1.8} />
        </Button>
        <Button
            feedback={false}
            {...{ [motionKey]: captionFeedback }}
            class="close-window"
            aria-label={localization.text({ message: "window-close-settings" })}
            onclick={() => onAction({ kind: "close" })}
        >
            <span class="caption-fill" aria-hidden="true" {@attach captionFill}></span>
            <MorphIcon icon="m6 6 12 12M18 6 6 18" size={16} strokeWidth={1.8} />
        </Button>
    </div>
    <div class="titlebar-separator" aria-hidden="true"></div>
</header>

<style>
/* Controls and separator occupy disjoint grid rows, never overlapping layers. */
.titlebar { display: grid; grid-template-columns: minmax(0, 1fr) 138px; grid-template-rows: minmax(0, 1fr) 1px; min-width: 0; height: 2.75rem; flex-shrink: 0; color: var(--text-chrome); }
.titlebar-separator { grid-column: 1 / -1; background: var(--border-subtle); }
.drag-region { display: flex; min-width: 0; align-items: center; padding-left: var(--space-5); cursor: default; }
.drag-region span { pointer-events: none; font-size: var(--settings-description-size); line-height: var(--settings-description-line-height); font-weight: var(--settings-heading-weight); }
/* Adjacent visual and pointer regions share the same fixed grid geometry. */
.window-controls { --caption-feedback-duration: 150ms; display: grid; grid-template-columns: repeat(3, 46px); min-height: 0; }
.window-controls :global(button) { --caption-hover-background: var(--settings-caption-hover); position: relative; isolation: isolate; display: flex; align-items: center; justify-content: center; width: auto; min-width: 0; height: auto; min-height: 0; margin: 0; padding: 0; border: 0; border-radius: 0; background: transparent; color: inherit; cursor: default; }
/* Keep the fill constant and fade a non-interactive layer. Background-color
   transitions showed a stale painted frame at completion in Windows WebView2. */
.window-controls .caption-fill { position: absolute; inset: 0; z-index: -1; pointer-events: none; background: var(--caption-hover-background); opacity: 0; }
.window-controls :global(button:hover:not(:disabled, [aria-disabled="true"])) { background: transparent; color: inherit; }
.window-controls :global(button:hover:not(:disabled, [aria-disabled="true"]) .caption-fill) { opacity: 1; }
.window-controls :global(.close-window) { --caption-hover-background: var(--settings-caption-close-hover); }
.window-controls :global(.close-window:hover:not(:disabled, [aria-disabled="true"])) { color: var(--settings-caption-close-foreground); }
.window-controls :global(svg) { pointer-events: none; stroke-linecap: butt; stroke-linejoin: miter; }
</style>
