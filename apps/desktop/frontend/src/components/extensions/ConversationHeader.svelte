<script lang="ts">
import { onMount, tick } from "svelte";
import { localization } from "../../localization/state.svelte";
import { uiActivity } from "../../ui/activity";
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

const tooltipId = $props.id();
const active = $derived($uiActivity.visible && $uiActivity.focused);
let actionsElement = $state<HTMLDivElement>();
let tooltipElement = $state<HTMLSpanElement>();
let highlightedElement = $state<HTMLElement | null>(null);
let highlightVisible = $state(false);
let highlightMoving = $state(false);
let highlightBox = $state({ x: 0, y: 0, width: 0, height: 0 });
let tooltipActionId = $state<string | null>(null);
let tooltipLabel = $state("");
let tooltipVisible = $state(false);
let tooltipX = $state(0);
let tooltipTimer: ReturnType<typeof setTimeout> | undefined;
let tooltipGeneration = 0;

onMount(() =>
{
    const unsubscribe = uiActivity.subscribe(activity =>
    {
        if (!activity.visible || !activity.focused)
        {
            _clearHighlight();
            _hideTooltip();
        }
    });

    let lastWidth = -1;
    let lastHeight = -1;
    const container = actionsElement;
    let observer: ResizeObserver | undefined;
    if (container)
    {
        observer = new ResizeObserver(entries =>
        {
            const rect = entries[0]?.contentRect;
            const nextWidth = Math.round(rect?.width ?? container.offsetWidth);
            const nextHeight = Math.round(rect?.height ?? container.offsetHeight);
            // Ignore the initial ResizeObserver observation so first-frame hover slides stay intact.
            if (lastWidth < 0)
            {
                lastWidth = nextWidth;
                lastHeight = nextHeight;
                return;
            }
            if (nextWidth === lastWidth && nextHeight === lastHeight)
            {
                return;
            }
            lastWidth = nextWidth;
            lastHeight = nextHeight;
            if (highlightedElement && highlightedElement.isConnected)
            {
                highlightMoving = false;
                _measureHighlight(highlightedElement);
                if (tooltipVisible)
                {
                    void _positionTooltip(highlightedElement);
                }
            }
        });
        observer.observe(container);
    }

    return () =>
    {
        unsubscribe();
        observer?.disconnect();
        clearTimeout(tooltipTimer);
        tooltipTimer = undefined;
    };
});

$effect(() =>
{
    void actions;
    const container = actionsElement;
    const target = highlightedElement;
    if (
        !active || view.setup || !container || !target || !target.isConnected
        || target.hasAttribute("disabled") || !container.contains(target)
    )
    {
        _clearHighlight();
        _hideTooltip();
    }
});

function _clearHighlight(): void
{
    highlightVisible = false;
    highlightMoving = false;
    highlightedElement = null;
}

function _hideTooltip(): void
{
    clearTimeout(tooltipTimer);
    tooltipTimer = undefined;
    tooltipGeneration += 1;
    tooltipVisible = false;
    tooltipActionId = null;
}

function _measureHighlight(target: HTMLElement): void
{
    const boxWidth = target.offsetWidth || target.getBoundingClientRect().width;
    const boxHeight = target.offsetHeight || target.getBoundingClientRect().height;
    highlightBox = {
        x: target.offsetLeft,
        y: target.offsetTop,
        width: boxWidth,
        height: boxHeight
    };
}

function _moveHighlight(target: HTMLElement, allowGlide: boolean): void
{
    if (!active || !actionsElement || target.hasAttribute("disabled"))
    {
        _clearHighlight();
        return;
    }
    const alreadyOnTarget = highlightVisible && highlightedElement === target;
    if (!alreadyOnTarget)
    {
        highlightMoving = allowGlide && highlightVisible;
        highlightedElement = target;
        _measureHighlight(target);
        highlightVisible = true;
    }
}

async function _positionTooltip(target: HTMLElement): Promise<boolean>
{
    const generation = ++tooltipGeneration;
    await tick();
    if (
        generation !== tooltipGeneration || !active || !actionsElement || !tooltipElement
        || !target.isConnected || highlightedElement !== target
    )
    {
        return false;
    }
    const containerRect = actionsElement.getBoundingClientRect();
    const tipWidth = tooltipElement.offsetWidth;
    const rawLeft = target.offsetLeft + target.offsetWidth / 2 - tipWidth / 2;
    const minLeft = 12 - containerRect.left;
    const maxLeft = window.innerWidth - 12 - containerRect.left - tipWidth;
    tooltipX = Math.round(Math.min(Math.max(rawLeft, minLeft), Math.max(minLeft, maxLeft)));
    return true;
}

function _showTooltipForPointer(target: HTMLElement, action: Action, label: string): void
{
    if (!action.icon)
    {
        _hideTooltip();
        return;
    }
    tooltipActionId = action.id;
    tooltipLabel = label;
    if (tooltipVisible)
    {
        clearTimeout(tooltipTimer);
        tooltipTimer = undefined;
        void _positionTooltip(target);
        return;
    }
    if (tooltipTimer !== undefined)
    {
        return;
    }
    tooltipTimer = setTimeout(() =>
    {
        tooltipTimer = undefined;
        const currentTarget = highlightedElement;
        if (!active || !currentTarget || currentTarget.hasAttribute("disabled") || !tooltipActionId)
        {
            return;
        }
        void _positionTooltip(currentTarget).then(ready =>
        {
            if (ready)
            {
                tooltipVisible = true;
            }
        });
    }, 300);
}

function _showTooltipImmediate(target: HTMLElement, action: Action, label: string): void
{
    clearTimeout(tooltipTimer);
    tooltipTimer = undefined;
    if (!action.icon)
    {
        _hideTooltip();
        return;
    }
    tooltipActionId = action.id;
    tooltipLabel = label;
    void _positionTooltip(target).then(ready =>
    {
        if (ready)
        {
            tooltipVisible = true;
        }
    });
}

function _handlePointerEnter(event: PointerEvent, action: Action, label: string): void
{
    if (event.pointerType === "touch")
    {
        return;
    }
    const target = event.currentTarget as HTMLElement;
    _moveHighlight(target, true);
    if (!target.hasAttribute("disabled"))
    {
        _showTooltipForPointer(target, action, label);
    }
    else
    {
        _hideTooltip();
    }
}

function _handleFocusIn(event: FocusEvent, action: Action, label: string): void
{
    const target = event.currentTarget as HTMLElement;
    if (target.matches(":focus-visible"))
    {
        _moveHighlight(target, false);
        _showTooltipImmediate(target, action, label);
    }
}

function _handleActionsFocusOut(): void
{
    queueMicrotask(() =>
    {
        if (!actionsElement)
        {
            return;
        }
        const hovered = actionsElement.matches(":hover");
        const focused = Boolean(actionsElement.querySelector(":focus-visible"));
        if (!hovered && !focused)
        {
            _clearHighlight();
            _hideTooltip();
        }
    });
}

function _handlePointerLeave(): void
{
    const focused = actionsElement?.querySelector<HTMLElement>(":focus-visible");
    if (focused)
    {
        _moveHighlight(focused, false);
        const focusedActionId = focused.dataset.actionId;
        const focusedAction = focusedActionId
            ? actions.find(action => action.id === focusedActionId)
            : undefined;
        if (focusedAction)
        {
            _showTooltipImmediate(
                focused,
                focusedAction,
                presentation.text(focusedAction.title, localization.locale)
            );
            return;
        }
    }
    _clearHighlight();
    _hideTooltip();
}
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
    <div
        class="conversation-actions"
        role="group"
        bind:this={actionsElement}
        onpointerleave={_handlePointerLeave}
        onfocusout={_handleActionsFocusOut}
    >
        {#if !view.setup}
            <span
                class="actions-highlight"
                class:visible={highlightVisible}
                class:moving={highlightMoving}
                style:transform={`translate3d(${highlightBox.x}px, ${highlightBox.y}px, 0px)`}
                style:width={`${highlightBox.width}px`}
                style:height={`${highlightBox.height}px`}
                aria-hidden="true"
            ></span>
            {#each actions as action (action.id)}
                {@const label = presentation.text(action.title, localization.locale)}
                <Button
                    class={action.icon ? "icon-button header-action" : "icon-button text-action header-action"}
                    feedback={false}
                    pressFeedback={true}
                    disabled={!action.enabled}
                    data-action-id={action.id}
                    aria-label={label}
                    aria-describedby={action.icon && tooltipVisible && tooltipActionId === action.id
                    ? tooltipId
                    : undefined}
                    title={action.icon ? undefined : label}
                    onclick={() =>
                    {
                        _hideTooltip();
                        onInvokeAction(action);
                    }}
                    onpointerenter={event => _handlePointerEnter(event, action, label)}
                    onfocusin={event => _handleFocusIn(event, action, label)}
                    onkeydown={event =>
                    {
                        if (event.key === "Escape")
                        {
                            _hideTooltip();
                        }
                    }}
                >
                    {#if action.icon}
                        <ActionSymbol name={action.icon} plain />
                    {:else}
                        {label}
                    {/if}
                </Button>
            {/each}
            <span
                bind:this={tooltipElement}
                id={tooltipId}
                role={tooltipVisible ? "tooltip" : undefined}
                class="header-action-tooltip"
                class:visible={tooltipVisible && active}
                style:left={`${tooltipX}px`}
                aria-hidden={!tooltipVisible || !active}
            >
                {tooltipLabel}
            </span>
        {/if}
    </div>
    <ScanProgress label={view.loading ? presentation.text(view.loading, localization.locale) : null} />
</header>

<style>
header { position: relative; z-index: 5; flex-shrink: 0; display: flex; align-items: center; gap: var(--space-2); box-sizing: border-box; height: var(--search-height); padding: 0 var(--space-5) 0 var(--collection-icon-inset); border-bottom: 1px solid var(--border-subtle); }
header :global(.icon-button) { display: inline-flex; align-items: center; justify-content: center; width: 1.875rem; height: 1.875rem; min-height: 0; line-height: 1; padding: 0; flex-shrink: 0; border-radius: var(--control-radius); color: var(--text-secondary); }
@media (min-width: 760px) { header { padding-inline-end: var(--conversation-inset); } }
header :global(svg) { display: block; }
header :global(.text-action) { width: auto; padding-inline: .625rem; gap: var(--space-1); font-size: var(--font-control); font-weight: 500; line-height: 1; }
.conversation-mark { --icon-size: 1.125rem; display: grid; place-items: center; width: 1.875rem; height: 1.875rem; border-radius: 8px; color: var(--accent); background: var(--control-surface); flex-shrink: 0; }
h1 { min-width: 0; max-width: min(28rem, 40vw); margin: 0; font-size: var(--font-row); line-height: 2rem; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.conversation-actions { position: relative; display: flex; align-items: center; gap: .25rem; margin-inline-start: auto; }
.actions-highlight { position: absolute; top: 0; left: 0; z-index: 0; pointer-events: none; border-radius: 8px; background: var(--surface-hovered); opacity: 0; transition: opacity 140ms ease; }
.actions-highlight.visible { opacity: 1; transition: opacity 120ms ease; }
.actions-highlight.moving { transition: transform 180ms cubic-bezier(0.23, 1, 0.32, 1), opacity 120ms ease; }
header :global(.header-action) { position: relative; z-index: 1; border-radius: 8px; color: var(--text-secondary); background: transparent; transition: color 140ms ease, background-color 120ms ease, transform var(--motion-enter) cubic-bezier(0.23, 1, 0.32, 1); }
@media (hover: hover) and (pointer: fine) {
  header :global(.header-action:hover:not(:disabled, [aria-disabled="true"])) { color: var(--text-primary); background: transparent; }
}
header :global(.header-action:focus-visible:not(:disabled, [aria-disabled="true"])) { color: var(--text-primary); background: transparent; }
header :global(.header-action:active:not(:disabled, [aria-disabled="true"])) { color: var(--text-primary); background: var(--surface-pressed); transform: scale(0.95); }
.header-action-tooltip { position: absolute; top: calc(100% + 8px); z-index: 30; pointer-events: none; user-select: none; -webkit-user-select: none; padding: .28rem .55rem; border: 1px solid var(--border-subtle); border-radius: var(--control-radius); background: var(--surface-popup); color: var(--text-primary); box-shadow: var(--shadow-popup); font-size: var(--font-control); font-weight: 500; line-height: 1.25; white-space: nowrap; transform-origin: top center; opacity: 0; visibility: hidden; transform: translateY(-3px) scale(0.95); transition: opacity 100ms ease, transform 100ms cubic-bezier(0.23, 1, 0.32, 1), visibility 0s linear 100ms; }
.header-action-tooltip.visible { opacity: 1; visibility: visible; transform: translateY(0) scale(1); transition: opacity 130ms cubic-bezier(0.23, 1, 0.32, 1), transform 130ms cubic-bezier(0.23, 1, 0.32, 1), visibility 0s; }
:global(:root[data-ui-active="false"]) .actions-highlight, :global(:root[data-ui-active="false"]) header :global(.header-action), :global(:root[data-ui-active="false"]) .header-action-tooltip { transition: none; transform: none; }
@media (prefers-reduced-motion: reduce) {
  .actions-highlight, header :global(.header-action), .header-action-tooltip { transition: none; transform: none; }
}
.title-editor { position: relative; min-width: 0; flex: 0 1 auto; width: max-content; max-width: min(28rem, 40vw); height: 2rem; margin: 0; }
.title-mirror { display: block; min-width: 2ch; overflow: hidden; visibility: hidden; white-space: pre; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
.title-editor input { position: absolute; inset: 0; min-width: 0; width: 100%; box-sizing: border-box; height: 2rem; padding: 0; color: var(--text-primary); background: transparent; border: 0; box-shadow: inset 0 -1px var(--accent); border-radius: 0; outline: none; font: inherit; font-size: var(--font-row); font-weight: 600; line-height: 2rem; }
@media (max-width: 480px) { .conversation-mark { display: none; } }
</style>
