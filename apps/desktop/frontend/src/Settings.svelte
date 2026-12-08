<script lang="ts">
import { onMount, untrack } from "svelte";

import { settingsBridge } from "./bridge/settingsBridge";
import SelectionHighlight from "./components/motion/SelectionHighlight.svelte";
import Button from "./components/ui/Button.svelte";
import ScrollArea from "./components/ui/ScrollArea.svelte";
import { operationErrorText } from "./localization/operation-errors";
import { localization } from "./localization/state.svelte";
import AboutSettings from "./settings/AboutSettings.svelte";
import ExtensionSettingsPage from "./settings/ExtensionSettingsPage.svelte";
import "./settings/fields.css";
import GeneralSettings from "./settings/GeneralSettings.svelte";
import { revealSetting } from "./settings/reveal";
import { SettingsController } from "./settings/SettingsController.svelte";
import SettingsSidebar from "./settings/SettingsSidebar.svelte";
import SettingsTitleBar from "./settings/SettingsTitleBar.svelte";
import SettingsToast from "./settings/SettingsToast.svelte";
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
    const element = document.getElementById(anchor);
    if (!element || !detailViewport?.contains(element))
    {
        highlightedTarget = null;
        return false;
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

<div class="settings-window" class:maximized={controller.maximized} class:native-controls={!controller.customControls}>
    <SettingsToast
        message={controller.notification}
        onDismiss={() => controller.clearNotification()}
    />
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
        <ScrollArea class="settings-detail" bind:viewport={detailViewport}><section
                class="content"
                bind:this={detailContent}
                aria-label={localization.text({ message: "settings-content" })}
                aria-busy={controller.loading}
            >
                {#if controller.loading}
                    <div class="empty-state" role="status">{localization.text({ message: "settings-loading" })}</div>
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
                    {@const selectedExtension = controller.selected}
                    <ExtensionSettingsPage
                        extension={selectedExtension}
                        state={controller.selectedState}
                        presentation={controller.presentations.get(selectedExtension.id)!}
                        toggling={controller.toggling.has(selectedExtension.id)}
                        togglingStartedAt={controller.toggling.get(selectedExtension.id)}
                        groups={controller.groups}
                        text={(value, scope) => controller.text(value, scope)}
                        onToggleEnabled={(id, enabled) => controller.setEnabled(id, enabled)}
                        onPickDirectory={(extensionId, key) => controller.pickDirectory(extensionId, key)}
                        onInvokeAction={(actionId, confirmed) =>
                        controller.invokeAction({
                            extensionId: selectedExtension.id,
                            instanceId: selectedExtension.instanceId!,
                            actionId,
                            confirmed
                        })}
                        onNotify={error => controller.notify(error)}
                    />
                {/if}
                <SelectionHighlight container={detailContent} target={highlightedTarget} />
            </section></ScrollArea>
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

.settings { display: grid; min-height: 0; flex: 1; grid-template-columns: var(--settings-sidebar-width) minmax(0, 1fr); width: 100%; height: 100%; background: var(--surface-window); color: var(--text-primary); font-size: var(--font-meta); }
.sidebar { display: flex; flex-direction: column; min-height: 0; gap: var(--space-4); padding: 20px 10px 12px; border-right: 1px solid var(--border-subtle); background: var(--settings-sidebar-surface); }
.content { position: relative; isolation: isolate; min-width: 0; min-height: 100%; }
.empty-state p { max-width: 100%; white-space: pre-wrap; overflow-wrap: anywhere; }
.empty-state { display: grid; min-height: 100%; place-content: center; justify-items: center; gap: 12px; padding: 24px; text-align: center; }
@media (width < 800px) { .settings-window { --settings-sidebar-width: 12rem; } }
</style>
