import { createCatalogState } from "./catalog";
import { createComposerFixture } from "./composer-fixture";
import { createConversationFixture } from "./conversation-events";
import { createListFixture } from "./list-events";
import { ResourceSet } from "../../../src/localization/ResourceSet";
import { applicationResources, applicationScope, readFixtureResources } from "../localization";
import { navigateSettings } from "../settingsBridge";

import type { LauncherFixtureControls } from "./LauncherFixtureControls";
import type { LauncherFixtureState } from "./LauncherFixtureState";
import type { NanikaBridge } from "../../../src/bridge/NanikaBridge";
import type { SearchResult } from "../../../src/generated/SearchResult";

/**
 * Create an isolated Launcher verification bridge and scenario controls by composing domain fixtures.
 * @param search URL query string selecting scenario state and platform
 * @param onNavigateSettings Optional Settings navigation handler used when opening Settings
 */
export function createLauncherFixtureBridge(
    search = location.search,
    onNavigateSettings: (extensionId?: string) => void = navigateSettings
): {
    bridge: NanikaBridge;
    controls: LauncherFixtureControls;
    installWindowHooks(): void;
}
{
    const { params, variant, localizedViews, results, searchTitles, initialSnapshot } = createCatalogState(search);
    let transcriptKeys: string[] = [];
    let transcriptEpoch = 0;
    let publishedResults: SearchResult[] = [];

    const state: LauncherFixtureState = {
        params,
        variant,
        localizedViews,
        results,
        searchTitles,
        continuousChunks: new Map<string, string[]>(),
        submissionTexts: new Map<string, string>(),
        listener: undefined,
        coveredConversation: null,
        coveredConversationInput: undefined,
        snapshot: initialSnapshot,
        publish(includeResults = true): void
        {
            state.snapshot.revision++;
            const current = state.snapshot.navigation.current;
            if (current?.view.kind === "conversation")
            {
                const keys = current.view.conversation.messages.map(message => message.document.id);
                // Match the real backend: replacement/reordering changes source identity, append does not.
                if (keys.length < transcriptKeys.length || transcriptKeys.some((key, index) => keys[index] !== key))
                {
                    transcriptEpoch++;
                }
                transcriptKeys = keys;
                current.view.conversation.transcript = {
                    id: `${current.view.conversation.binding}:${transcriptEpoch}`,
                    revision: state.snapshot.revision,
                    count: current.view.conversation.messages.length
                };
            }
            const next = structuredClone(state.snapshot);
            // The real bridge retains the previous array when the host omits an unchanged result window.
            publishedResults = includeResults ? next.results : publishedResults;
            next.results = publishedResults;
            void state.listener?.(next);
        }
    };

    const composerFixture = createComposerFixture(state);
    const listFixture = createListFixture(state);
    const conversationFixture = createConversationFixture(state, listFixture.readText);

    const bridge: NanikaBridge = {
        readResources: async request => readFixtureResources(request.scope),
        readStartupDiagnostic: async sessionId =>
        {
            if (
                sessionId !== state.snapshot.sessionId
                || (state.variant !== "startup-failure" && state.variant !== "startup-diagnostic-error")
            )
            {
                throw new Error("No startup diagnostic");
            }
            document.documentElement.dataset.startupDiagnosticReads = String(
                Number(document.documentElement.dataset.startupDiagnosticReads ?? 0) + 1
            );
            if (
                state.variant === "startup-diagnostic-error"
                && document.documentElement.dataset.startupDiagnosticReads === "1"
            )
            {
                throw Object.assign(new Error("Startup diagnostic transport failed"), {
                    kind: "host",
                    code: "startupDiagnosticUnavailable"
                });
            }
            return {
                error: { kind: "host", code: "hostStorageUnavailable" },
                diagnostic: `SQLITE_CANTOPEN: /Example/私密/nanika.db\n${"Original diagnostic detail\n".repeat(80)}`
            };
        },
        openSession: async callback =>
        {
            state.listener = callback;
            if (state.variant === "failure")
            {
                throw new Error("Fixture search unavailable");
            }
            if (state.variant === "startup-failure" || state.variant === "startup-diagnostic-error")
            {
                state.snapshot = {
                    ...state.snapshot,
                    results: [],
                    totalResults: 0,
                    phase: "error",
                    error: { kind: "host", code: "hostStorageUnavailable" }
                };
            }
            if (state.variant === "loading" || state.variant === "empty")
            {
                state.snapshot = {
                    ...state.snapshot,
                    results: [],
                    totalResults: 0,
                    phase: state.variant === "loading" ? "searching" : "ready"
                };
            }
            state.publish();
            return {
                sessionId: 1,
                localization: { preference: "system", locale: "en", revision: 1 },
                version: "0.1.0",
                platform: state.params.get("platform") === "windows" ? "windows" : "macos",
                maxQueryChars: 1024,
                resourceOrigin: location.origin
            };
        },
        closeSession: async () =>
        {
            state.listener = undefined;
        },
        publishQuery: async request =>
        {
            document.documentElement.dataset.queryCount = String(
                Number(document.documentElement.dataset.queryCount ?? 0) + 1
            );
            document.documentElement.dataset.maximumQueryLength = String(
                Math.max(
                    Number(document.documentElement.dataset.maximumQueryLength ?? 0),
                    Array.from(request.query).length
                )
            );
            if (state.variant === "query-error" && request.query === "app")
            {
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "searchSubmissionFailed",
                    detail: "Original query <diagnostic>"
                });
            }
            const filtered = state.results.filter(item =>
            {
                return state.searchTitles.get(item.entryId)?.some(title => title.includes(request.query.toLowerCase()));
            });
            state.snapshot = {
                ...state.snapshot,
                query: request.query,
                requestId: request.requestId,
                phase: "searching",
                results: [],
                totalResults: 0
            };
            state.publish();
            await new Promise(resolve =>
            {
                requestAnimationFrame(resolve);
            });
            state.snapshot = {
                ...state.snapshot,
                query: request.query,
                requestId: request.requestId,
                results: filtered,
                totalResults: filtered.length,
                phase: "ready",
                resultRevision: state.snapshot.resultRevision + 1
            };
            state.publish();
        },
        readResults: async () =>
        {},
        invokeCandidate: listFixture.invokeCandidate,
        viewEvent: async request =>
        {
            document.documentElement.dataset.viewEventCount = String(
                Number(document.documentElement.dataset.viewEventCount ?? 0) + 1
            );
            if (request.operation.kind === "event" && request.operation.event.kind === "actionInvoked")
            {
                document.documentElement.dataset.actionInvocationCount = String(
                    Number(document.documentElement.dataset.actionInvocationCount ?? 0) + 1
                );
            }
            await listFixture.handleErrorSimulation(request);
            state.snapshot.navigation = { ...state.snapshot.navigation, error: null };
            if (request.operation.kind === "back")
            {
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1,
                    routeIds: state.coveredConversation ? [state.coveredConversation.routeId] : [],
                    current: state.coveredConversation
                };
                if (state.coveredConversation?.view.kind === "conversation")
                {
                    state.snapshot.navigation.conversationInput = state.coveredConversationInput;
                }
                else
                {
                    delete state.snapshot.navigation.conversationInput;
                }
                state.coveredConversation = null;
                state.coveredConversationInput = undefined;
                state.publish();
            }
            const conversationReceipt = await conversationFixture.handleEvent(request);
            if (conversationReceipt)
            {
                return conversationReceipt;
            }
            const listReceipt = await listFixture.handleListEvent(request);
            if (listReceipt)
            {
                return listReceipt;
            }
            return {
                viewRevision: state.snapshot.navigation.current?.revision ?? 1,
                navigationRevision: state.snapshot.navigation.revision
            };
        },
        dismissLauncher: async () =>
        {
            document.documentElement.dataset.dismissed = "true";
        },
        openSettings: async extensionId =>
        {
            onNavigateSettings(extensionId);
            location.assign(`?surface=settings${extensionId ? `&extension=${encodeURIComponent(extensionId)}` : ""}`);
        },
        readKeyboardLayout: async () => ({ KeyK: "T" }),
        readContextMenu: listFixture.readContextMenu,
        invokeContextMenu: listFixture.invokeContextMenu,
        readSource: conversationFixture.readSource,
        readText: conversationFixture.readText,
        readConfigurationMenu: listFixture.readConfigurationMenu,
        invokeConfigurationMenu: listFixture.invokeConfigurationMenu,
        pickComposerFiles: composerFixture.pickComposerFiles,
        openLocalFile: async () => undefined,
        subscribeComposerDrops: composerFixture.subscribeComposerDrops
    };

    const controls: LauncherFixtureControls = {
        ...listFixture.controls,
        ...conversationFixture.controls,
        changeLauncherLanguage(locale: "en" | "zh-Hans"): void
        {
            state.snapshot.localization = {
                preference: locale,
                locale,
                revision: state.snapshot.localization.revision + 1
            };
            state.publish(false);
        },
        setCatalogWarning(enabled: boolean): void
        {
            const applicationBundle = new ResourceSet(applicationResources);
            const message = { message: "error-refresh-catalog" };
            state.snapshot.warnings = enabled
                ? [
                    { extensionId: null, error: { kind: "host", code: "hostServicesUnavailable" } },
                    {
                        extensionId: applicationScope.extensionId,
                        error: {
                            kind: "extension",
                            error: {
                                error: {
                                    code: "refresh_failed",
                                    message,
                                    detail: Array.from(
                                        { length: 200 },
                                        (_, index) => `EACCES: /Example/应用/${index}`
                                    ).join("\n")
                                },
                                messages: {
                                    en: applicationBundle.format("en", message, "macos", 2048, false),
                                    "zh-Hans": applicationBundle.format("zh-Hans", message, "macos", 2048, false)
                                }
                            }
                        }
                    }
                ]
                : [];
            state.publish(false);
        }
    };

    return { bridge, controls, installWindowHooks: composerFixture.installWindowHooks };
}
