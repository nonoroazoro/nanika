<script lang="ts">
import { Tooltip } from "bits-ui";
import { flushSync, onMount, untrack } from "svelte";

import { settingsBridge } from "./bridge/settingsBridge";
import SelectionHighlight from "./components/motion/SelectionHighlight.svelte";
import Button from "./components/ui/Button.svelte";
import ScrollArea from "./components/ui/ScrollArea.svelte";
import { operationErrorText } from "./localization/operation-errors";
import { localization } from "./localization/state.svelte";
import XIcon from "./components/icons/XIcon.svelte";
import AboutSettings from "./settings/AboutSettings.svelte";
import { settingsErrorText } from "./settings/error-presentation";
import ExtensionSettingsPage from "./settings/ExtensionSettingsPage.svelte";
import "./settings/fields.css";
import GeneralSettings from "./settings/GeneralSettings.svelte";
import { revealSetting } from "./settings/reveal";
import { SettingsController } from "./settings/SettingsController.svelte";
import SettingsSidebar from "./settings/SettingsSidebar.svelte";
import SettingsTitleBar from "./settings/SettingsTitleBar.svelte";
import "./styles/settings.css";
import { isCompositionKey } from "./ui/keyboard";

import type { SettingsHostBridge } from "./bridge/SettingsHostBridge";
import type { SettingsSearchTarget } from "./generated/SettingsSearchTarget";

const { bridge = settingsBridge }: { bridge?: SettingsHostBridge; } = $props();
const activeBridge = untrack(() => bridge);
const controller = new SettingsController(activeBridge);

let detailViewport = $state<HTMLDivElement | null>(null);
let detailContent = $state<HTMLElement | null>(null);
let highlightedTarget = $state<HTMLElement | null>(null);
let extensionPage = $state<ReturnType<typeof ExtensionSettingsPage>>();
let searchInput = $state<HTMLInputElement>();

$effect(() =>
{
    document.documentElement.lang = localization.locale;
});

onMount(() =>
    controller.mount({
        onReveal: _revealAnchor,
        onClearHighlight: () =>
        {
            highlightedTarget = null;
        }
    })
);

function _revealAnchor(_page: string, target: SettingsSearchTarget, anchor: string): boolean
{
    if (target.kind === "command" && extensionPage?.clearCommandFilter())
    {
        flushSync();
    }
    const element = document.getElementById(anchor);
    if (!element || !detailViewport?.contains(element))
    {
        highlightedTarget = null;
        return false;
    }
    const opened = target.kind === "field" && Boolean(extensionPage?.openAdvancedForKey(target.key));
    if (opened)
    {
        flushSync();
    }
    if (target.kind === "page")
    {
        detailViewport.scrollTop = 0;
    }
    else
    {
        revealSetting(detailViewport, element);
    }
    highlightedTarget = null;
    if (target.kind !== "page")
    {
        highlightedTarget = element.matches(".settings-search-target")
            ? element
            : element.querySelector<HTMLElement>(".settings-search-target");
    }
    return true;
}

function _query(query: string): void
{
    highlightedTarget = null;
    controller.updateQuery(query);
}

async function _navigate(page: string, target: SettingsSearchTarget): Promise<void>
{
    if (controller.selection !== page)
    {
        highlightedTarget = null;
    }
    await controller.selectPage(page, target);
}

function _searchKeydown(event: KeyboardEvent): void
{
    const modifier = controller.customControls ? event.ctrlKey && !event.metaKey : event.metaKey && !event.ctrlKey;
    if (
        event.defaultPrevented || isCompositionKey(event) || event.altKey || event.shiftKey || !modifier
        || event.key.toLowerCase() !== "f"
    )
    {
        return;
    }
    event.preventDefault();
    if (!event.repeat)
    {
        searchInput?.focus({ preventScroll: true });
        searchInput?.select();
    }
}
</script>

<svelte:window onkeydown={_searchKeydown} />

<div class={["settings-window", { maximized: controller.maximized, "native-controls": !controller.customControls }]}>
    {#if controller.customControls}
        <SettingsTitleBar
            maximized={controller.maximized}
            onAction={action => controller.windowAction(action)}
        />
    {:else}
        <!-- Reserve the native caption row so its drag region cannot cover error actions. -->
        <div class="native-titlebar">
            <div
                class="native-drag-region"
                role="presentation"
                onmousedown={event =>
                {
                    if (event.button === 0 && event.detail === 1)
                    {
                        controller.windowAction({ kind: "drag" });
                    }
                }}
            >
            </div>
        </div>
    {/if}
    {#if controller.windowError}
        <div class="window-error" role="alert">
            <span>{
                operationErrorText(controller.windowError, localization.locale, value => localization.text(value))
            }</span>
            {#if controller.windowError.kind === "host" && controller.windowError.code === "settingsReadyFailed"}
                <Button
                    onclick={() =>
                    {
                        void controller.ready();
                    }}
                >{localization.text({ message: "action-retry" })}</Button>
            {/if}
        </div>
    {/if}
    {#if controller.presentationLoader.error}
        <div class="window-error" role="alert">
            <span>{
                operationErrorText(
                    controller.presentationLoader.error,
                    localization.locale,
                    value => localization.text(value)
                )
            }</span>
            <Button
                disabled={controller.presentationLoader.preparing}
                onclick={() =>
                {
                    void controller.mergeLifecycle();
                }}
            >
                {localization.text({ message: "action-retry" })}
            </Button>
        </div>
    {/if}
    <main class="settings">
        <aside class="sidebar" aria-label={localization.text({ message: "settings-navigation" })}>
            <SettingsSidebar
                extensions={controller.extensions}
                text={(value, scope) => controller.text(value, scope)}
                ready={controller.snapshot !== null && !controller.loadError}
                selection={controller.selection}
                revealed={controller.revealed}
                search={controller.search}
                bind:input={searchInput}
                searchShortcut={controller.searchShortcut}
                onQuery={_query}
                onNavigate={(page, target) =>
                {
                    void _navigate(page, target);
                }}
            />
        </aside>
        <div class="settings-detail-pane">
            {#if controller.notification}
                <div class="settings-banner-rail">
                    <div class="settings-banner-slot">
                        <div class="settings-banner" role="alert">
                            <span>{
                                settingsErrorText(
                                    controller.notification,
                                    localization.locale,
                                    value => localization.text(value)
                                )
                            }</span>
                            <Button
                                class="settings-banner-dismiss"
                                aria-label={localization.text({ message: "notification-dismiss" })}
                                onclick={() => controller.clearNotification()}
                            >
                                <XIcon size={14} strokeWidth={1.8} />
                            </Button>
                        </div>
                    </div>
                </div>
            {/if}
            <ScrollArea class="settings-detail" bind:viewport={detailViewport}><Tooltip.Provider
                    delayDuration={180}
                    skipDelayDuration={300}
                    disableHoverableContent
                ><section
                        class="content"
                        bind:this={detailContent}
                        aria-label={localization.text({ message: "settings-content" })}
                        aria-busy={controller.loading}
                    >
                        {#if controller.loading}
                            <div class="empty-state" role="status">
                                {localization.text({ message: "settings-loading" })}
                            </div>
                        {:else if controller.loadError}
                            <div class="empty-state" role="alert">
                                <p>
                                    {
                                        operationErrorText(controller.loadError, localization.locale, value => localization.text(value))
                                    }
                                </p>
                                <Button
                                    onclick={() =>
                                    {
                                        void controller.load();
                                    }}
                                >
                                    {localization.text({ message: "action-retry" })}
                                </Button>
                            </div>
                        {:else if controller.selection === "general" && controller.host}
                            <GeneralSettings
                                settings={controller.host}
                                sections={controller.snapshot?.generalSections ?? []}
                                startup={controller.startup}
                                onRecordShortcut={recording => activeBridge.recordShortcut(recording)}
                                onListenShortcut={handler => activeBridge.listenShortcut(handler)}
                                onStartupRetry={() =>
                                {
                                    void controller.loadStartup();
                                }}
                            />
                        {:else if controller.selection === "about" && controller.snapshot}
                            <AboutSettings version={controller.snapshot.version} />
                        {:else if controller.selected}
                            {const selectedExtension = $derived(controller.selected)}
                            <ExtensionSettingsPage
                                bind:this={extensionPage}
                                extension={selectedExtension}
                                resourceOrigin={controller.snapshot?.resourceOrigin ?? ""}
                                platform={controller.snapshot?.platform ?? null}
                                state={controller.selectedState}
                                presentation={controller.presentations.get(selectedExtension.id)!}
                                toggling={controller.toggling.has(selectedExtension.id)}
                                togglingStartedAt={controller.toggling.get(selectedExtension.id)}
                                groups={controller.groups}
                                text={(value, scope) => controller.text(value, scope)}
                                busyCommands={controller.busyCommandsFor(selectedExtension.id)}
                                commandErrors={controller.commandErrorsFor(selectedExtension.id)}
                                onToggleEnabled={(id, enabled) => controller.setEnabled(id, enabled)}
                                onSaveCommand={(command, patch) => controller.saveCommandPreference(selectedExtension.id, command, patch)}
                                onPickDirectory={(extensionId, key) => controller.pickDirectory(extensionId, key)}
                                onInvokeAction={(extensionId, instanceId, actionId, confirmed) =>
                                controller.invokeAction({
                                    extensionId,
                                    instanceId,
                                    actionId,
                                    confirmed
                                })}
                                inlineActionState={key => controller.inlinePropertyAction(selectedExtension.id, key)}
                                onInvokeInlineAction={(key, actionId) => controller.invokeInlinePropertyAction(selectedExtension.id, key, actionId)}
                                onClearInlineAction={key => controller.clearInlinePropertyAction(selectedExtension.id, key)}
                                onNotify={error => controller.notify(error)}
                                onClearHighlight={() =>
                                {
                                    highlightedTarget = null;
                                }}
                            />
                        {/if}
                        <SelectionHighlight container={detailContent} target={highlightedTarget} />
                    </section></Tooltip.Provider></ScrollArea>
        </div>
    </main>
</div>

<style>
.settings-window { --settings-sidebar-width: 13rem; position: relative; display: flex; flex-direction: column; width: 100%; height: 100%; overflow: clip; border: 1px solid var(--border-subtle); border-radius: var(--radius-window); background: var(--surface-window); }
.settings-window.maximized { border: 0; border-radius: 0; }
/* macOS owns the outer clipping and overlays native controls on these surfaces. */
.settings-window.native-controls { --settings-titlebar-height: 48px; border: 0; border-radius: 0; }
.native-titlebar { position: relative; flex-shrink: 0; height: var(--settings-titlebar-height); background: linear-gradient(to right, var(--settings-sidebar-surface) var(--settings-sidebar-width), var(--surface-window) var(--settings-sidebar-width)); }
.native-drag-region { position: absolute; z-index: 1; top: 0; right: 0; left: 96px; height: var(--settings-titlebar-height); cursor: default; -webkit-user-select: none; user-select: none; }
.native-controls .sidebar { padding-top: 0; }
.window-error { flex-shrink: 0; max-height: 30vh; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; padding: var(--space-2) var(--space-5); color: var(--text-danger); font-size: var(--font-control); }
.settings-detail-pane { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100%; }
:global(.settings-detail) { flex: 1; min-height: 0; }
.settings-banner-rail { flex-shrink: 0; padding-inline-end: calc(var(--scrollbar-size) + var(--space-1)); }
.settings-banner-slot { width: 100%; max-width: 52rem; margin: 0 auto; padding: var(--space-3) var(--space-6) var(--space-2); }
.settings-banner { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-3); padding: var(--space-2) var(--space-3); border: 1px solid color-mix(in srgb, var(--text-danger) 28%, var(--border-subtle)); border-radius: var(--radius-row); background: color-mix(in srgb, var(--text-danger) 6%, var(--surface-form)); color: var(--text-danger); font-size: var(--font-control); line-height: 1.45; animation: settings-banner-enter var(--motion-enter) var(--motion-ease); }
.settings-banner span { max-height: 30vh; overflow: auto; overflow-anchor: none; overscroll-behavior: contain; overflow-wrap: anywhere; white-space: pre-wrap; }
.settings-banner :global(.settings-banner-dismiss) { flex-shrink: 0; width: 1.375rem; height: 1.375rem; min-height: 1.375rem; padding: 0; border-radius: var(--control-radius); color: var(--text-secondary); }
@media (hover: hover) and (pointer: fine) {
    .settings-banner :global(.settings-banner-dismiss:hover) { color: var(--text-primary); }
}
@keyframes settings-banner-enter { from { opacity: 0; transform: translateY(-2px); } to { opacity: 1; transform: none; } }
:global(:root[data-ui-active="false"]) .settings-banner { animation: none; }
@media (prefers-reduced-motion: reduce) { .settings-banner { animation: none; } }
@media (width < 800px) { .settings-banner-slot { padding-inline: var(--space-4); } }

.settings { display: grid; min-height: 0; flex: 1; grid-template-columns: var(--settings-sidebar-width) minmax(0, 1fr); width: 100%; height: 100%; background: var(--surface-window); color: var(--text-primary); font-size: var(--font-meta); }
.sidebar { display: flex; flex-direction: column; min-height: 0; gap: var(--space-4); padding: 20px 10px 12px; border-right: 1px solid var(--border-subtle); background: var(--settings-sidebar-surface); }
.content { position: relative; isolation: isolate; min-width: 0; min-height: 100%; }
.empty-state p { max-width: 100%; white-space: pre-wrap; overflow-wrap: anywhere; }
.empty-state { display: grid; min-height: 100%; place-content: center; justify-items: center; gap: 12px; padding: 24px; text-align: center; }
@media (width < 800px) { .settings-window { --settings-sidebar-width: 12rem; } }
</style>
