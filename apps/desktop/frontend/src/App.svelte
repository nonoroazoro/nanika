<script lang="ts">
import { onMount, untrack } from "svelte";

import { tauriBridge } from "./bridge/tauriBridge";
import ConversationView from "./components/extensions/ConversationView.svelte";
import ExtensionMenuIdentity from "./components/extensions/ExtensionMenuIdentity.svelte";
import ExtensionView from "./components/extensions/ExtensionView.svelte";
import AppMenuBrand from "./components/launcher/AppMenuBrand.svelte";
import LauncherFailure from "./components/launcher/LauncherFailure.svelte";
import RootSearch from "./components/launcher/RootSearch.svelte";
import { styleMotion } from "./components/motion/style";
import Button from "./components/ui/Button.svelte";
import ContextMenu from "./components/ui/ContextMenu.svelte";
import { operationErrorText } from "./localization/operation-errors";
import { localization } from "./localization/state.svelte";
import { LauncherMenuController } from "./logic/LauncherMenuController.svelte";
import { LauncherSession } from "./logic/LauncherSession.svelte";
import { confirmationPending } from "./ui/confirmation";
import { isCompositionKey } from "./ui/keyboard";

import type { NanikaBridge } from "./bridge/NanikaBridge";

const { bridge = tauriBridge }: { bridge?: NanikaBridge; } = $props();
const activeBridge = untrack(() => bridge);

const failureMotion = styleMotion({
    properties: ["opacity", "transform"],
    enterFrom: { opacity: "0", transform: "translateY(6px) scale(0.98)" },
    duration: "--motion-enter"
});

const session = new LauncherSession(activeBridge);
const menus = new LauncherMenuController(session);
session.observeNavigationLifecycle({
    onDeactivate: () => menus.deactivate(),
    onRouteChange: () => menus.close()
});

$effect(() =>
{
    document.documentElement.lang = localization.locale;
});

onMount(() => session.mount());

function controlLauncherKeyboard(event: KeyboardEvent): void
{
    if (confirmationPending() || isCompositionKey(event))
    {
        return;
    }
    const platform = session.application?.platform;
    const settingsModifier = platform === "macos"
        ? event.metaKey && !event.ctrlKey
        : platform === "windows" && event.ctrlKey && !event.metaKey;
    if (settingsModifier && event.key === "," && !event.altKey && !event.shiftKey)
    {
        event.preventDefault();
        event.stopPropagation();
        if (!event.repeat)
        {
            menus.close();
            void session.openSettings(session.navigation.current?.extensionId);
        }
        return;
    }
    // Bits owns menu navigation and Escape; preventing default suppresses its handlers.
    if (event.target instanceof Element && event.target.closest("[role=menu]"))
    {
        return;
    }
    if (event.key === "Tab" && session.navigation.current?.view.kind !== "conversation")
    {
        event.preventDefault();
    }
}
</script>

<svelte:window onkeydowncapture={controlLauncherKeyboard} />

{#if session.failure}
    <LauncherFailure
        error={session.failure}
        startup={session.startupFailed}
        sessionId={session.application?.sessionId ?? null}
        onReadStartupDiagnostic={sessionId => activeBridge.readStartupDiagnostic(sessionId)}
    />
{:else}
    <svelte:boundary onerror={(error => session.fail(error))}>
        {#if session.navigation.current}
            {const currentRoute = $derived(session.navigation.current)}
            {#key currentRoute.routeId}
                {#if currentRoute.view.kind === "conversation"}
                    {const conversation = $derived(currentRoute.view.conversation)}
                    <ConversationView
                        view={conversation}
                        routeId={currentRoute.routeId}
                        revision={currentRoute.revision}
                        extensionId={currentRoute.extensionId}
                        resourceOrigin={session.application?.resourceOrigin ?? ""}
                        authority={session.navigation.conversationInput}
                        draftStore={session.conversationDrafts}
                        presentation={session.viewTexts!}
                        scope={session.viewScope}
                        busy={session.viewBusy}
                        error={session.viewError}
                        onEvent={(event, options) => session.sendViewEvent(event, options)}
                        onSourceRead={read =>
                        activeBridge.readSource({ sessionId: session.application?.sessionId ?? 0, routeId: currentRoute.routeId, read })}
                        onPickFiles={() =>
                        activeBridge.pickComposerFiles({
                            sessionId: session.application?.sessionId ?? 0,
                            routeId: currentRoute.routeId,
                            binding: conversation.binding
                        })}
                        onOpenLocalFile={target => session.openLocalFile(target)}
                        onListenDrop={activeBridge.subscribeComposerDrops}
                        onBack={() =>
                        {
                            void session.sendViewEvent(null, { priority: true });
                        }}
                    />
                {:else}
                    <ExtensionView
                        canLoadMore={session.viewCanLoadMore}
                        snapshot={currentRoute}
                        extensionName={session.viewPresentation!.name(localization.locale)}
                        presentation={session.viewTexts!}
                        resourceOrigin={session.application?.resourceOrigin ?? ""}
                        query={session.viewQuery}
                        busy={session.viewBusy}
                        error={session.viewError}
                        onQuery={(text, minimumItems) => session.changeViewQuery(text, minimumItems)}
                        onEvent={event => session.sendViewEvent(event)}
                        onConfigure={() => session.configureView()}
                        textScope={session.viewScope}
                        onReadText={read =>
                        activeBridge.readText({ sessionId: session.application?.sessionId ?? 0, routeId: currentRoute.routeId, read })}
                        onResume={() => session.resumeView()}
                        menuOpen={menus.open && menus.contextMenu?.settingsExtensionId === currentRoute.extensionId}
                        onMenu={trigger =>
                        {
                            void menus.showAppMenu(trigger, currentRoute);
                        }}
                        onContextMenu={(itemId, position) =>
                        menus.showContextMenu({
                            kind: "view",
                            routeId: currentRoute.routeId,
                            revision: currentRoute.revision,
                            itemId
                        }, position)}
                        onBack={() =>
                        {
                            void session.sendViewEvent(null, { priority: true });
                        }}
                    />
                {/if}
            {/key}
        {:else}
            <RootSearch
                presentations={session.rootPresentations}
                platform={session.application?.platform ?? null}
                searchState={session.rootSearchState}
                hasCompletedSearch={session.hasCompletedSearch}
                appMenuOpen={menus.open && menus.contextMenu?.request === null}
                onAppMenu={trigger =>
                {
                    void menus.showAppMenu(trigger);
                }}
                inputError={session.queryErrorText}
                busy={session.rootBusy}
                onQuery={query => session.publishQuery(query)}
                onRange={request => session.readResults(request)}
                onDismiss={() => session.dismissLauncher()}
                onInvoke={(result, actionId, invocation) => session.invokeCandidate(result, actionId, invocation, menus.open)}
                onContextMenu={(result, position) =>
                menus.showContextMenu({
                    kind: "search",
                    requestId: session.rootSearch.requestId,
                    resultRevision: session.rootSearch.resultRevision,
                    extensionId: result.extensionId,
                    entryId: result.entryId
                }, position)}
            />
        {/if}
        {#if session.presentationLoader.error
    || ((session.operationFailure || session.navigationError) && !session.navigation.current)}
            <div class="operation-failure-stack">
                {#if session.presentationLoader.error}
                    <div class="operation-failure" role="alert" {@attach failureMotion}>
                        <span class="operation-failure-message">{
                            operationErrorText(
                                session.presentationLoader.error,
                                localization.locale,
                                value => localization.text(value)
                            )
                        }</span>
                        <Button
                            variant="outline"
                            disabled={session.presentationLoader.preparing || !session.canRetryPresentation}
                            onclick={() => session.retryPresentation()}
                        >{localization.text({ message: "action-retry" })}</Button>
                    </div>
                {/if}
                {#if (session.operationFailure || session.navigationError) && !session.navigation.current}
                    <div class="operation-failure" role="alert" {@attach failureMotion}>
                        <span class="operation-failure-message">{
                            session.operationErrorText ?? session.navigationError
                        }</span>
                    </div>
                {/if}
            </div>
        {/if}
        <ContextMenu
            text={value => menus.text(value)}
            actions={menus.contextMenu?.actions ?? []}
            sections={menus.sections}
            position={menus.contextMenu?.position ?? null}
            anchor={menus.contextMenu?.anchor}
            heading={menus.heading}
            shortcuts={menus.contextMenu?.shortcuts}
            open={menus.open}
            onClose={() => menus.close()}
            onClosed={() => menus.clearIfClosed()}
            onInvoke={id =>
            {
                void menus.invoke(id);
            }}
        >
            {#snippet footer()}
                {#if menus.contextMenu?.settingsExtensionId}
                    <ExtensionMenuIdentity name={menus.heading!} iconUrl={menus.contextMenu.extensionIconUrl!} />
                {:else if session.application}<AppMenuBrand version={session.application.version} />{/if}
            {/snippet}
        </ContextMenu>
        {#snippet failed()}
            <main class="fatal" role="alert">{localization.text({ message: "launcher-display-failed" })}</main>
        {/snippet}
    </svelte:boundary>
{/if}

<style>
.fatal {
  display: grid;
  width: 100%;
  height: 100%;
  place-content: center;
  gap: var(--space-2);
  padding: var(--space-6);
  border: 0;
  border-radius: var(--radius-window);
  background: var(--surface-window);
  color: var(--text-primary);
  text-align: center;
}

.operation-failure-stack {
  position: absolute;
  inset-inline: var(--space-4);
  bottom: calc(3rem + var(--space-3));
  z-index: 8;
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  pointer-events: none;
}

.operation-failure {
  pointer-events: auto;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  max-height: 35vh;
  overflow: auto;
  padding: var(--space-3);
  border: 1px solid var(--border-danger);
  border-radius: var(--radius-row);
  background: var(--surface-popup);
  box-shadow: var(--shadow-popup);
  color: var(--text-primary);
  font-size: var(--font-meta);
}

.operation-failure-message {
  min-width: 0;
  flex: 1 1 auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
