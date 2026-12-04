<script lang="ts">
import { motionAvailability } from "../motion/policy";
import { CriticalSpring } from "../motion/CriticalSpring";
import { navigationRail } from "./navigation-rail";
import VirtualList from "../virtual/VirtualList.svelte";
import { VirtualCollection } from "../virtual/VirtualCollection";
import { Popover } from "bits-ui";
import { createAttachmentKey } from "svelte/attachments";
import { onDestroy, tick, untrack } from "svelte";
import { localization } from "../../localization/state.svelte";
import { isCompositionKey } from "../../ui/keyboard";
import { uiActivity } from "../../ui/activity";
import Button from "../ui/Button.svelte";
import SelectionHighlight from "../motion/SelectionHighlight.svelte";
import { Motion } from "../motion/Motion";
import EmptyState from "../ui/EmptyState.svelte";
import SearchIcon from "../icons/SearchIcon.svelte";
import ScrollArea from "../ui/ScrollArea.svelte";
import type { Attachment } from "svelte/attachments";
import { buttonMotion } from "../motion/style";
import type { ConversationAnchor } from "./ConversationAnchor";

const { anchors, current, onJump }: {
    anchors: ConversationAnchor[];
    current: string | null;
    onJump: (id: string) => void;
} = $props();
const motionKey = createAttachmentKey();
const directoryId = $props.id();
const directoryMotion: Attachment<HTMLElement> = element =>
{
    const fade = new Motion(element);
    const shape = new Motion(element);
    let open = element.dataset.state === "open";
    let restShape = shape.read(["transform"]);
    let restFade = fade.read(["opacity"]);
    const transition = (initial: boolean): void =>
    {
        const ease = getComputedStyle(element).getPropertyValue("--motion-ease").trim();
        const token = open ? "--motion-enter" : "--motion-exit";
        let fromShape = restShape;
        if (initial)
        {
            fromShape = { transform: "translateX(6px) scale(0.98)" };
        }
        else if (shape.running)
        {
            fromShape = shape.read(["transform"]);
        }
        let fromFade = restFade;
        if (initial)
        {
            fromFade = { opacity: "0" };
        }
        else if (fade.running)
        {
            fromFade = fade.read(["opacity"]);
        }
        const nextShape = shape.destination(["transform"]);
        const nextFade = fade.destination(["opacity"]);
        restShape = nextShape;
        restFade = nextFade;
        fade.between(fromFade, nextFade, token, ease);
        shape.between(fromShape, nextShape, token, ease);
    };
    if (open)
    {
        transition(true);
    }
    const observer = new MutationObserver(() =>
    {
        const next = element.dataset.state === "open";
        if (open !== next)
        {
            open = next;
            transition(false);
        }
    });
    observer.observe(element, { attributes: true, attributeFilter: ["data-state"] });
    return () =>
    {
        observer.disconnect();
        fade.destroy();
        shape.destroy();
    };
};
let keyboardTarget = $state<string | null>(null);
let openingTarget = $state<string | null>(null);
let open = $state(false);
let query = $state("");
let trigger = $state<HTMLButtonElement | null>(null);
let content = $state<HTMLDivElement | null>(null);
let searchHeight = $state(0);
let placementTop = $state<number | null>(null);
let windowHeight = $state(0);
const pinnedTop = $derived(
    placementTop === null ? null : Math.max(16, Math.min(placementTop, windowHeight - searchHeight - 48))
);
// Capture only this opening's placement. The positioning library still owns horizontal
// collisions; filtering changes height downward without moving the native IME anchor.
const pinnedAnchor = $derived(
    pinnedTop === null ? null : {
        getBoundingClientRect: () =>
        {
            const rect = trigger!.getBoundingClientRect();
            return new DOMRect(rect.x, pinnedTop!, rect.width, 0);
        }
    }
);
$effect(() =>
{
    if (!content)
    {
        placementTop = null;
    }
});
let railHeight = $state(0);
const railCapacity = $derived(Math.min(48, Math.max(24, Math.floor((railHeight - 20) / 8))));
let resultsViewport = $state<HTMLDivElement | null>(null);
let pointerOpened = false;
let pinOnClick = false;
let list = $state<HTMLElement | null>(null);
let selectedButton = $state<HTMLElement | null>(null);

const options = new VirtualCollection<ConversationAnchor>();
let virtualOptions = $state<VirtualList<ConversationAnchor>>();
let optionVersion = $state(0);
let timer: ReturnType<typeof setTimeout> | undefined;
const matches = $derived(
    anchors.filter(anchor => anchor.text.toLocaleLowerCase().includes(query.toLocaleLowerCase().trim()))
);
$effect(() =>
{
    const items = matches;
    untrack(() => options.reset(items));
});
const highlighted = $derived.by(() =>
{
    if (matches.some(anchor => anchor.id === keyboardTarget))
    {
        return keyboardTarget;
    }
    if (matches.some(anchor => anchor.id === current))
    {
        return current;
    }
    return query ? matches[0]?.id ?? null : null;
});
$effect(() =>
{
    const mounted = optionVersion;
    if (!highlighted || mounted < 0)
    {
        selectedButton = null;
        return;
    }
    selectedButton = list?.querySelector<HTMLElement>('[data-highlighted="true"]') ?? null;
});

// Opening owns a reveal intent until the reader interacts. Estimated rows and the
// floating viewport settle independently, so retain the target through both measurements.
$effect(() =>
{
    const target = openingTarget;
    const viewport = resultsViewport;
    const version = optionVersion;
    const element = list;
    if (!open || !target || !viewport || !element || version < 0)
    {
        return;
    }
    const reveal = () =>
        untrack(() =>
        {
            const index = matches.findIndex(anchor => anchor.id === target);
            virtualOptions?.ensureVisible(index, searchHeight + 8);
            const row = element.querySelector<HTMLElement>(`[id="${directoryId}-result-${index}"]`);
            if (row)
            {
                const bounds = row.getBoundingClientRect();
                const region = viewport.getBoundingClientRect();
                const top = region.top + searchHeight + 8;
                if (bounds.bottom > region.bottom)
                {
                    viewport.scrollTop += bounds.bottom - region.bottom;
                }
                else if (bounds.top < top)
                {
                    viewport.scrollTop += bounds.top - top;
                }
            }
        });
    reveal();
    const observer = new ResizeObserver(reveal);
    observer.observe(viewport);
    observer.observe(element);
    if (selectedButton)
    {
        observer.observe(selectedButton);
    }
    return () => observer.disconnect();
});

// CSS owns natural height. Animate only the change between rendered and natural geometry.
$effect(() =>
{
    const element = content;
    if (!element)
    {
        return;
    }
    const motion = new Motion(element);
    let initialized = false;
    let revision = 0;
    $effect.pre(() =>
    {
        matches.map(anchor => anchor.text).join("\n");
        if (!initialized)
        {
            initialized = true;
            return;
        }
        const ticket = ++revision;
        const before = motion.read(["height"]);
        void tick().then(() =>
        {
            if (content === element && ticket === revision)
            {
                const destination = motion.destination(["height"]);
                motion.between(before, destination, "--motion-selection");
            }
        });
    });
    return () =>
    {
        revision++;
        motion.destroy();
    };
});

// Selection always uses the real question ID, never an index in sampled context.
const activeIndex = $derived(anchors.findIndex(anchor => anchor.id === current));
const railMotion = motionAvailability();
let railPosition = $state(-1);
let railConversation = "";
const railSpring = new CriticalSpring(-1, value =>
{
    railPosition = value;
});
$effect(() =>
{
    const target = activeIndex;
    const enabled = $railMotion;
    const element = trigger;
    const count = anchors.length;
    const conversationRoot = anchors[0]?.id ?? "";
    untrack(() =>
    {
        const switchedConversation = conversationRoot !== railConversation;
        railConversation = conversationRoot;
        const instant = !enabled
            || !element
            || switchedConversation
            || railSpring.value < 0
            || railSpring.value > count - 1
            || target < 0;
        railSpring.set(target, instant);
    });
});
const railLayout = $derived(navigationRail(anchors.length, railPosition, railCapacity));

$effect(() =>
{
    if (!$uiActivity.visible || !$uiActivity.focused)
    {
        clearTimeout(timer);
        open = false;
    }
});
// The open outline owns navigation keys even when focus remains on its trigger or a result.
$effect(() =>
{
    if (!open || !$uiActivity.visible || !$uiActivity.focused)
    {
        return;
    }
    document.addEventListener("keydown", _navigateResults, true);
    return () => document.removeEventListener("keydown", _navigateResults, true);
});
onDestroy(() =>
{
    clearTimeout(timer);
    railSpring.destroy();
});

function _enter(event: PointerEvent): void
{
    clearTimeout(timer);
    if (open || event.buttons !== 0 || !matchMedia("(hover: hover) and (pointer: fine)").matches)
    {
        return;
    }
    timer = setTimeout(() =>
    {
        pointerOpened = true;
        open = true;
        void _opened(true);
    }, 250);
}

function _leave(): void
{
    clearTimeout(timer);
    timer = setTimeout(() =>
    {
        if (pointerOpened && !content?.contains(document.activeElement))
        {
            open = false;
        }
    }, 180);
}

async function _opened(value: boolean): Promise<void>
{
    clearTimeout(timer);
    if (!value)
    {
        openingTarget = null;
        query = "";
        keyboardTarget = null;
        return;
    }
    openingTarget = current;
    placementTop = null;
    await tick();
    if (!open || !content)
    {
        return;
    }
    optionVersion++;
}

function _navigateResults(event: KeyboardEvent): void
{
    if (
        !open || event.defaultPrevented || isCompositionKey(event) || event.altKey || event.ctrlKey || event.metaKey
        || event.shiftKey
        || !["ArrowUp", "ArrowDown", "Enter"].includes(event.key)
    )
    {
        return;
    }
    openingTarget = null;
    event.preventDefault();
    event.stopPropagation();
    if (!matches.length)
    {
        return;
    }
    if (event.key === "Enter")
    {
        const target = highlighted ?? matches[0]?.id;
        if (target && !event.repeat)
        {
            _jump(target);
        }
        return;
    }
    const index = matches.findIndex(anchor => anchor.id === highlighted);
    let next = event.key === "ArrowDown" ? 0 : matches.length - 1;
    if (index >= 0)
    {
        next = Math.max(0, Math.min(matches.length - 1, index + (event.key === "ArrowDown" ? 1 : -1)));
    }
    keyboardTarget = matches[next]?.id ?? null;
    virtualOptions?.ensureVisible(next, searchHeight + 8);
    void tick().then(() =>
    {
        optionVersion++;
        if (!selectedButton || !resultsViewport)
        {
            return;
        }
        const row = selectedButton.getBoundingClientRect();
        const viewport = resultsViewport.getBoundingClientRect();
        const visibleTop = viewport.top + (list ? parseFloat(getComputedStyle(list).paddingTop) : searchHeight);
        if (row.top < visibleTop)
        {
            resultsViewport.scrollTop += row.top - visibleTop;
        }
        else if (row.bottom > viewport.bottom)
        {
            resultsViewport.scrollTop += row.bottom - viewport.bottom;
        }
    });
}

function _jump(id: string): void
{
    // A directory is a persistent reading control, not a one-shot menu.
    openingTarget = null;
    pointerOpened = false;
    clearTimeout(timer);
    keyboardTarget = null;
    onJump(id);
}

function _pinPlacement(): void
{
    if (placementTop !== null || !content || !trigger)
    {
        return;
    }
    const rect = trigger.getBoundingClientRect();
    const height = content.offsetHeight;
    placementTop = Math.max(16, Math.min(rect.top + (rect.height - height) / 2, windowHeight - height - 16));
}
</script>

<svelte:window bind:innerHeight={windowHeight} />

<aside class="question-navigation" aria-label={localization.text({ message: "conversation-navigation" })}>
    <div class="rail-slot" bind:clientHeight={railHeight}>
        {#if anchors.length > 1}
            <Popover.Root bind:open onOpenChange={_opened}>
                <Popover.Trigger
                    bind:ref={trigger}
                    {...{ [motionKey]: buttonMotion }}
                    class="question-rail"
                    aria-label={localization.text({ message: "conversation-navigation" })}
                    onpointerenter={_enter}
                    onpointerleave={_leave}
                    onpointerdown={() =>
                    {
                        clearTimeout(timer);
                        // Clicking a hover-opened rail pins the directory open instead of closing it.
                        pinOnClick = open && pointerOpened;
                        pointerOpened = false;
                    }}
                    onclick={event =>
                    {
                        if (pinOnClick)
                        {
                            pinOnClick = false;
                            event.preventDefault();
                            content?.querySelector<HTMLInputElement>(".question-filter")?.focus({ preventScroll: true });
                        }
                    }}
                    onkeydown={() =>
                    {
                        pointerOpened = false;
                    }}
                >
                    <span class="rail-marks" aria-hidden="true" style:height={`${railLayout.height}px`}>
                        <!-- One continuous critically damped position drives conveyor offsets,
                             optical edge tapering, and active blue weight together. -->
                        {#each railLayout.marks as mark (anchors[mark.index]!.id)}
                            <span
                                class="rail-mark"
                                style:translate={`0 ${mark.offset}px`}
                                data-question-id={anchors[mark.index]!.id}
                                style:--rail-activation={mark.activation}
                                style:--rail-edge={mark.edge}
                                class:current={mark.index === Math.round(railPosition)}
                            ></span>
                        {/each}
                    </span>
                </Popover.Trigger>
                <Popover.Portal>
                    <Popover.Content
                        bind:ref={content}
                        {...{ [motionKey]: directoryMotion }}
                        class="popup-surface question-directory"
                        style={`--question-search-height: ${searchHeight}px; --directory-available-height: ${
                            pinnedTop === null ? windowHeight - 32 : windowHeight - pinnedTop - 16
                        }px`}
                        trapFocus={false}
                        side="left"
                        align={pinnedTop === null ? "center" : "start"}
                        customAnchor={pinnedAnchor}
                        sideOffset={10}
                        collisionPadding={16}
                        onwheel={() =>
                        {
                            openingTarget = null;
                        }}
                        onpointerdown={() =>
                        {
                            openingTarget = null;
                        }}
                        ontouchstart={() =>
                        {
                            openingTarget = null;
                        }}
                        onpointerenter={() => clearTimeout(timer)}
                        onpointerleave={_leave}
                        onOpenAutoFocus={event =>
                        {
                            if (pointerOpened)
                            {
                                event.preventDefault();
                            }
                        }}
                        onCloseAutoFocus={event => event.preventDefault()}
                        onEscapeKeydown={event =>
                        {
                            event.stopPropagation();
                            trigger?.focus({ preventScroll: true });
                        }}
                    >
                        <div class="question-search" bind:clientHeight={searchHeight}>
                            <input
                                class="question-filter"
                                role="combobox"
                                aria-expanded={open}
                                aria-autocomplete="list"
                                aria-controls={`${directoryId}-results`}
                                aria-activedescendant={selectedButton?.id}
                                aria-label={localization.text({ message: "conversation-filter-questions" })}
                                placeholder={localization.text({ message: "conversation-filter-questions" })}
                                bind:value={query}
                                maxlength={256}
                                onbeforeinput={_pinPlacement}
                                oncompositionstart={_pinPlacement}
                                oninput={() =>
                                {
                                    _pinPlacement();
                                    openingTarget = null;
                                    keyboardTarget = null;
                                    void tick().then(() =>
                                    {
                                        if (resultsViewport)
                                        {
                                            resultsViewport.scrollTop = 0;
                                        }
                                    });
                                }}
                            />
                        </div>
                        <ScrollArea
                            class="question-list question-results"
                            bind:viewport={resultsViewport}
                        >
                            <div
                                class="question-options"
                                bind:this={list}
                                id={`${directoryId}-results`}
                                role="listbox"
                                aria-label={localization.text({ message: "conversation-navigation" })}
                            >
                                {#if matches.length}
                                    <VirtualList
                                        bind:this={virtualOptions}
                                        collection={options}
                                        itemKey={anchor => anchor.id}
                                        estimate={anchor => anchor.text.length > 30 ? 62 : 38}
                                        viewport={resultsViewport}
                                        ownsScrollMetric
                                        overscan={120}
                                        onVersion={() =>
                                        {
                                            optionVersion++;
                                        }}
                                    >
                                        {#snippet children(anchor: ConversationAnchor, index: number)}
                                            <div class="question-option-row">
                                                <Button
                                                    class="question-entry"
                                                    id={`${directoryId}-result-${index}`}
                                                    role="option"
                                                    aria-selected={anchor.id === highlighted}
                                                    data-highlighted={anchor.id === highlighted ? "true" : undefined}
                                                    pressFeedback={false}
                                                    aria-current={anchor.id === current ? "location" : undefined}
                                                    onclick={() => _jump(anchor.id)}
                                                >
                                                    <span class="question-excerpt">{
                                                        anchor.text || localization.text({ message: "conversation-role-user" })
                                                    }</span>
                                                </Button>
                                            </div>
                                        {/snippet}
                                    </VirtualList>
                                {:else}
                                    <div class="question-empty">
                                        <EmptyState
                                            title={localization.text({ message: "conversation-filter-questions" })}
                                            description={localization.text({ message: "conversation-no-questions" })}
                                        >
                                            {#snippet icon()}<SearchIcon size={28} strokeWidth={1.5} />{/snippet}
                                        </EmptyState>
                                    </div>
                                {/if}
                                <SelectionHighlight container={list} target={selectedButton} />
                            </div>
                        </ScrollArea>
                    </Popover.Content>
                </Popover.Portal>
            </Popover.Root>
        {/if}
    </div>
</aside>

<style>
.question-navigation { position: absolute; inset-block: 0; inset-inline-end: .375rem; width: 2.5rem; display: flex; flex-direction: column; align-items: center; padding-block: .75rem; box-sizing: border-box; pointer-events: none; }
.rail-slot { display: flex; flex: 1; min-height: 0; align-items: center; justify-content: center; width: 100%; }
:global(.question-rail) { width: 2rem; max-height: 100%; overflow: hidden; min-height: 2.25rem; padding: .625rem .4375rem; border: 0; border-radius: 12px; pointer-events: auto; }
.rail-marks { position: relative; width: 100%; display: block; }
.rail-mark { position: absolute; top: 0; inset-inline: 0; margin-inline: auto; width: 12px; height: 2px; flex-shrink: 0; border-radius: 2px; background: color-mix(in srgb, var(--text-secondary) 38%, transparent); opacity: var(--rail-edge); transform-origin: center; transform: scaleX(calc((.55 + .45 * var(--rail-edge)) * (1 - var(--rail-activation)) + 1.5 * var(--rail-activation))); }
.rail-mark::after { content: ""; position: absolute; inset: 0; border-radius: inherit; background: var(--accent); opacity: var(--rail-activation); }
:global(.question-directory) { display: flex; flex-direction: column; box-sizing: border-box; width: min(20rem, calc(100vw - 5rem)); max-height: min(26rem, calc(100vh - 7rem), var(--directory-available-height)); background: var(--surface-window); padding: .625rem calc(var(--scrollbar-size) + 2 * var(--space-1)); border-radius: 14px; transform: translateX(0) scale(1); transform-origin: right center; }
:global(.question-directory[data-state="closed"]) { opacity: 0; transform: translateX(6px) scale(0.98); }
.question-search { position: relative; z-index: 3; flex-shrink: 0; border-radius: 8px; background: var(--surface-window); }
.question-filter { width: 100%; box-sizing: border-box; flex-shrink: 0; display: block; margin: 0; padding: .5rem .625rem; border-radius: 8px; border: 1px solid var(--border-subtle); background: transparent; color: var(--text-primary); font-size: var(--font-meta); transition: border-color var(--motion-control) var(--motion-ease); }
.question-filter:focus { border-color: var(--accent); }
:global(:root[data-ui-active="false"]) .question-filter { transition: none; }
@media (prefers-reduced-motion: reduce) {
  .question-filter { transition: none; }
}

/* Put the shared scrollbar in the panel gutter, not inside the content column. */
:global(.question-list) { min-height: 0; flex: 0 1 auto; margin-block-start: calc(-1 * var(--question-search-height)); margin-inline-end: calc(-1 * (var(--scrollbar-size) + var(--space-1))); }
:global(.question-list .scroll-viewport) { overflow-anchor: none; }
.question-options { position: relative; padding-block-start: calc(var(--question-search-height) + .5rem); }
:global(.question-entry) { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; justify-content: start; text-align: start; box-sizing: border-box; width: 100%; padding: .375rem .625rem; border: 0; border-radius: 8px; font-size: var(--font-meta); line-height: 1.5; position: relative; z-index: 2; color: var(--text-secondary); background: transparent; }
/* Match Settings: foreground-only hover; SelectionHighlight owns the sole background. */
@media (hover: hover) and (pointer: fine) {
  :global(button.question-entry:hover:not(:disabled)) { background: transparent; color: var(--text-primary); }
}
:global(button.question-entry:focus-visible) { background: transparent; color: var(--text-primary); }
:global(button.question-entry[data-highlighted="true"]), :global(button.question-entry[data-highlighted="true"]:is(:hover, :focus-visible)) { color: var(--accent); background: transparent; }
.question-options { --surface-selected: var(--surface-accent); }

.question-option-row { padding-block-end: .125rem; }
.question-excerpt { min-width: 0; max-height: 3em; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
.question-empty { display: grid; place-items: center; margin: 0; }
.question-empty :global(.empty-state) { box-sizing: border-box; padding: .75rem .5rem; gap: .375rem; }
.question-empty :global(.empty-icon) { margin-bottom: .25rem; }
.question-empty :global(.empty-description) { margin: 0; }
.question-empty :global(.empty-title) { margin: 0; font-size: var(--font-meta); }
</style>
