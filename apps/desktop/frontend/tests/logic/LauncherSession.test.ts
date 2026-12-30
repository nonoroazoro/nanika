import assert from "node:assert/strict";
import { beforeEach, expect, test, vi } from "vitest";

const harness = vi.hoisted(() =>
{
    let visible = true;
    let focused = true;
    const subscribers = new Set<(activity: { focused: boolean; visible: boolean; }) => void>();
    return {
        confirmAction: vi.fn<() => Promise<{ confirmed: boolean; skipFutureConfirmation: boolean; }>>()
            .mockResolvedValue({ confirmed: true, skipFutureConfirmation: false }),
        confirmationPending: vi.fn<() => boolean>().mockReturnValue(false),
        invalidate: vi.fn(),
        publishActivity(nextVisible: boolean, nextFocused = true): void
        {
            visible = nextVisible;
            focused = nextFocused;
            for (const listener of subscribers)
            {
                listener({ visible, focused });
            }
        },
        resetActivity(): void
        {
            visible = true;
            focused = true;
        },
        uiActivity: {
            subscribe(listener: (activity: { focused: boolean; visible: boolean; }) => void): () => void
            {
                subscribers.add(listener);
                listener({ visible, focused });
                return () =>
                {
                    subscribers.delete(listener);
                };
            }
        }
    };
});

vi.mock("../../src/ui/activity", () => ({ uiActivity: harness.uiActivity }));
vi.mock("../../src/ui/confirmation", () => ({
    confirmAction: harness.confirmAction,
    confirmationPending: harness.confirmationPending
}));
vi.mock("../../src/syntax/service", () => ({
    syntaxService: {
        invalidate: harness.invalidate,
        suspend: vi.fn(),
        cache: { clear: vi.fn() }
    }
}));

import { LauncherSession } from "../../src/logic/LauncherSession.svelte";

import type { NanikaBridge } from "../../src/bridge/NanikaBridge";
import type { Action } from "../../src/generated/Action";
import type { PreparedResources } from "../../src/generated/PreparedResources";
import type { SearchResult } from "../../src/generated/SearchResult";
import type { RootSearchSnapshot } from "../../src/types/RootSearchSnapshot";

beforeEach(() =>
{
    harness.resetActivity();
    harness.confirmAction.mockClear();
    harness.confirmAction.mockResolvedValue({ confirmed: true, skipFutureConfirmation: false });
    harness.invalidate.mockClear();
});

test("session defers presentation while hidden, applies text invalidations immediately, and confirms invocations", async () =>
{
    let channel: ((snapshot: RootSearchSnapshot) => Promise<void> | void) | undefined;
    const closeSession = vi.fn().mockResolvedValue(undefined);
    const invokeCandidate = vi.fn().mockResolvedValue(4);
    const viewEvent = vi.fn().mockResolvedValue({ viewRevision: 2, navigationRevision: 5 });
    const bridge = _stubBridge({
        openSession: vi.fn<NanikaBridge["openSession"]>(async listener =>
        {
            channel = listener;
            return {
                sessionId: 11,
                version: "0.1.0",
                localization: { preference: "en", locale: "en", revision: 1 },
                platform: "macos",
                maxQueryChars: 128,
                resourceOrigin: "http://127.0.0.1"
            };
        }),
        closeSession,
        invokeCandidate,
        viewEvent
    });

    const onDeactivate = vi.fn<() => void>();
    const session = new LauncherSession(bridge, {
        onDeactivate,
        onSearchCommitted: async () => Promise.resolve()
    });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(11);
        });
        assert.ok(channel);

        const result = _searchResult({
            actions: [{
                id: "empty-trash",
                title: "Empty Trash",
                style: "destructive",
                enabled: true,
                allow_default_execution: false,
                confirmation_title: "Empty Trash?",
                confirmation_description: "Permanent action.",
                group: null
            }]
        });

        await session.publishQuery("trash");
        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 2,
            resultRevision: 2,
            query: "trash",
            results: [result],
            totalResults: 1
        }));
        expect(session.rootSearch.results).toHaveLength(1);
        expect(session.hasCompletedSearch).toBe(true);

        // Hide the launcher and verify invalidations still apply while presentation defers.
        harness.publishActivity(false, false);
        expect(onDeactivate).toHaveBeenCalledTimes(1);

        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 3,
            resultRevision: 2,
            query: "trash",
            results: [result],
            totalResults: 1,
            textInvalidations: [{
                extensionId: "com.example.test",
                instanceId: 1,
                text: { documents: ["doc-1"] }
            }],
            navigation: {
                revision: 3,
                routeIds: [1],
                current: {
                    routeId: 1,
                    extensionId: "com.example.test",
                    extensionName: "Example",
                    extensionIconUrl: "icon.png",
                    instanceId: 1,
                    generation: 1,
                    viewId: "list",
                    revision: 1,
                    view: {
                        kind: "list",
                        list: {
                            title: "List",
                            search_placeholder: "Filter",
                            search_text: "initial",
                            empty_title: "Empty",
                            empty_description: "",
                            has_more: false,
                            layout: "plain",
                            collection_id: "col",
                            sections: [],
                            selection: null,
                            detail: null,
                            filter: null
                        }
                    }
                },
                error: null
            }
        }));
        expect(harness.invalidate).toHaveBeenCalledWith(JSON.stringify([11, "com.example.test", 1]), "doc-1");
        expect(session.navigation.revision).toBe(0);

        // Restoring visibility publishes the deferred snapshot and updates view input getters.
        harness.publishActivity(true, true);
        await vi.waitFor(() =>
        {
            expect(session.navigation.revision).toBe(3);
        });
        expect(session.viewQuery).toBe("initial");
        expect(session.viewCanLoadMore).toBe(true);

        // Priority back navigation bypasses normal waiting cleanly.
        await session.sendViewEvent(null, { priority: true });
        expect(viewEvent).toHaveBeenCalledWith({
            sessionId: 11,
            routeId: 1,
            revision: 1,
            operation: { kind: "back" }
        });

        // Confirm candidate activation from Root Search.
        await session.invokeCandidate(result, "empty-trash", "default", false);
        expect(harness.confirmAction).toHaveBeenCalledTimes(1);
        expect(invokeCandidate).toHaveBeenCalledWith({
            sessionId: 11,
            requestId: 1,
            resultRevision: 2,
            extensionId: "com.example.test",
            entryId: "entry-1",
            actionId: "empty-trash",
            invocation: "confirmed"
        });
        expect(session.rootBusy).toBe(true);

        // Unconfirmed invocations dispatch synchronously before yielding so rapid shortcut repeats are bounded.
        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 4,
            resultRevision: 2,
            query: "trash",
            results: [result],
            totalResults: 1,
            navigation: { revision: 4, routeIds: [], current: null, error: null }
        }));
        expect(session.rootBusy).toBe(false);
        const unconfirmedAction: Action = {
            id: "reveal",
            title: "Reveal",
            style: "secondary",
            enabled: true,
            allow_default_execution: false,
            group: null
        };
        const shortcutResult = _searchResult({ actions: [unconfirmedAction] });
        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 5,
            resultRevision: 3,
            query: "trash",
            results: [shortcutResult],
            totalResults: 1,
            navigation: { revision: 4, routeIds: [], current: null, error: null }
        }));
        const pendingInvoke = Promise.withResolvers<number>();
        invokeCandidate.mockImplementationOnce(async () => pendingInvoke.promise);
        const beforeCalls = invokeCandidate.mock.calls.length;
        const firstShortcut = session.invokeCandidate(shortcutResult, "reveal", "explicit", false);
        const duplicateShortcut = session.invokeCandidate(shortcutResult, "reveal", "explicit", false);
        expect(invokeCandidate.mock.calls.length).toBe(beforeCalls + 1);
        expect(harness.confirmAction).toHaveBeenCalledTimes(1);
        pendingInvoke.resolve(4);
        await Promise.all([firstShortcut, duplicateShortcut]);

        // Pending confirmation modal blocks candidate invocation even for explicit shortcuts.
        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 6,
            resultRevision: 4,
            query: "trash",
            results: [shortcutResult],
            totalResults: 1,
            navigation: { revision: 6, routeIds: [], current: null, error: null }
        }));
        harness.confirmationPending.mockReturnValueOnce(true);
        const blockedCalls = invokeCandidate.mock.calls.length;
        await session.invokeCandidate(shortcutResult, "reveal", "explicit", false);
        expect(invokeCandidate).toHaveBeenCalledTimes(blockedCalls);
    }
    finally
    {
        dispose();
    }
    expect(closeSession).toHaveBeenCalledWith(11);
});

test("invokeConfigurationMenuAction guards against stale route/instance switches and isolates failures", async () =>
{
    let channel: ((snapshot: RootSearchSnapshot) => Promise<void> | void) | undefined;
    const pendingConfig = Promise.withResolvers<undefined>();
    const invokeConfigurationMenu = vi.fn().mockImplementation(async () => pendingConfig.promise);
    const bridge = _stubBridge({
        invokeConfigurationMenu,
        openSession: vi.fn<NanikaBridge["openSession"]>(async listener =>
        {
            channel = listener;
            return {
                sessionId: 15,
                version: "0.1.0",
                localization: { preference: "en", locale: "en", revision: 1 },
                platform: "macos",
                maxQueryChars: 128,
                resourceOrigin: "http://127.0.0.1"
            };
        })
    });

    const session = new LauncherSession(bridge, { onSearchCommitted: async () => Promise.resolve() });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(15);
        });
        assert.ok(channel);
        const routeOne: RootSearchSnapshot["navigation"]["current"] = {
            routeId: 7,
            extensionId: "com.example.test",
            extensionName: "Test",
            extensionIconUrl: "icon.png",
            instanceId: 2,
            generation: 1,
            viewId: "main",
            revision: 1,
            view: {
                kind: "list",
                list: {
                    title: "List",
                    search_placeholder: "Filter",
                    search_text: "",
                    empty_title: "Empty",
                    empty_description: "",
                    has_more: false,
                    layout: "plain",
                    collection_id: "c",
                    sections: [],
                    selection: null,
                    detail: null,
                    filter: null
                }
            }
        };
        await channel(_rootSnapshot({
            sessionId: 15,
            revision: 1,
            navigation: { revision: 1, routeIds: [7], current: routeOne, error: null }
        }));

        // Mismatched route/instance is rejected without invoking bridge.
        const rejected = await session.invokeConfigurationMenuAction(
            { sessionId: 15, routeId: 7, instanceId: 99 },
            { kind: "action", id: "reset", confirmed: false }
        );
        expect(rejected).toBe(false);
        expect(invokeConfigurationMenu).not.toHaveBeenCalled();

        // Matching route invokes bridge; if route navigates away before rejection, stale error is suppressed.
        const running = session.invokeConfigurationMenuAction(
            { sessionId: 15, routeId: 7, instanceId: 2 },
            { kind: "action", id: "reset", confirmed: false }
        );
        expect(session.configurationPending).toBe(true);
        await channel(_rootSnapshot({
            sessionId: 15,
            revision: 2,
            navigation: { revision: 2, routeIds: [], current: null, error: null }
        }));
        pendingConfig.reject(new Error("stale failure"));
        expect(await running).toBe(true);
        expect(session.configurationPending).toBe(false);
        expect(session.operationFailure).toBeNull();
    }
    finally
    {
        dispose();
    }
});

test("rootPresentations and rootSearch.results stay synchronized across narrowing queries and stale resource loads", async () =>
{
    let channel: ((snapshot: RootSearchSnapshot) => Promise<void> | void) | undefined;
    const deferredBeta = Promise.withResolvers<PreparedResources>();
    const readResources = vi.fn<NanikaBridge["readResources"]>(async request =>
    {
        if (request.scope.extensionId === "com.example.beta")
        {
            return deferredBeta.promise;
        }
        return _preparedResources(request.scope.identity);
    });
    const bridge = _stubBridge({
        readResources,
        openSession: vi.fn<NanikaBridge["openSession"]>(async listener =>
        {
            channel = listener;
            return {
                sessionId: 12,
                version: "0.1.0",
                localization: { preference: "en", locale: "en", revision: 1 },
                platform: "macos",
                maxQueryChars: 128,
                resourceOrigin: "http://127.0.0.1"
            };
        })
    });

    const session = new LauncherSession(bridge, { onSearchCommitted: async () => Promise.resolve() });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(12);
        });
        assert.ok(channel);

        const alphaResult: SearchResult = {
            ..._searchResult(),
            extensionId: "com.example.alpha",
            entryId: "alpha-1",
            resourceScope: {
                extensionId: "com.example.alpha",
                identity: "alpha@1"
            }
        };
        const betaResult: SearchResult = {
            ..._searchResult(),
            extensionId: "com.example.beta",
            entryId: "beta-1",
            resourceScope: {
                extensionId: "com.example.beta",
                identity: "beta@1"
            }
        };

        // Initial results contain both alpha and beta.
        const initialUpdate = channel(_rootSnapshot({
            sessionId: 12,
            requestId: 0,
            revision: 1,
            resultRevision: 1,
            results: [alphaResult, betaResult],
            totalResults: 2
        }));
        deferredBeta.resolve(_preparedResources("beta@1"));
        await initialUpdate;
        expect(session.rootSearch.results.map(item => item.extensionId)).toEqual([
            "com.example.alpha",
            "com.example.beta"
        ]);
        expect(session.rootPresentations.has("com.example.alpha")).toBe(true);
        expect(session.rootPresentations.has("com.example.beta")).toBe(true);

        // Narrowing update awaits a fresh resource load for requestId 1, then requestId 2 supersedes it in flight.
        const deferredNarrow = Promise.withResolvers<PreparedResources>();
        readResources.mockImplementationOnce(async () => deferredNarrow.promise);
        await session.publishQuery("alpha");
        const narrowedAlpha: SearchResult = {
            ...alphaResult,
            instanceId: 2,
            resourceScope: {
                extensionId: "com.example.alpha",
                identity: "alpha@2"
            }
        };
        const staleNarrowing = channel(_rootSnapshot({
            sessionId: 12,
            requestId: 1,
            revision: 2,
            resultRevision: 2,
            query: "alpha",
            results: [narrowedAlpha],
            totalResults: 1
        }));
        await vi.waitFor(() =>
        {
            expect(readResources).toHaveBeenCalledTimes(3);
        });
        await session.publishQuery("alpha 2");
        deferredNarrow.resolve(_preparedResources("alpha@2"));
        await staleNarrowing;

        // Superseded narrowing snapshot must not prune beta from rootPresentations while beta is still rendered.
        expect(session.rootSearch.results.map(item => item.extensionId)).toEqual([
            "com.example.alpha",
            "com.example.beta"
        ]);
        expect(session.rootPresentations.has("com.example.alpha")).toBe(true);
        expect(session.rootPresentations.has("com.example.beta")).toBe(true);

        // Current narrowing snapshot commits narrowed results and presentations together.
        await channel(_rootSnapshot({
            sessionId: 12,
            requestId: 2,
            revision: 3,
            resultRevision: 3,
            query: "alpha 2",
            results: [{ ...narrowedAlpha, entryId: "alpha-2" }],
            totalResults: 1
        }));
        expect(session.rootSearch.results.map(item => item.entryId)).toEqual(["alpha-2"]);
        expect(session.rootPresentations.has("com.example.alpha")).toBe(true);
        expect(session.rootPresentations.has("com.example.beta")).toBe(false);
    }
    finally
    {
        dispose();
    }
});

test("skippable confirmation sends disableConfirmation only when user opts out", async () =>
{
    let channel: ((snapshot: RootSearchSnapshot) => Promise<void> | void) | undefined;
    const invokeCandidate = vi.fn().mockResolvedValue(2);
    const bridge = _stubBridge({
        openSession: vi.fn<NanikaBridge["openSession"]>(async listener =>
        {
            channel = listener;
            return {
                sessionId: 11,
                version: "0.1.0",
                localization: { preference: "en", locale: "en", revision: 1 },
                platform: "macos",
                maxQueryChars: 128,
                resourceOrigin: "http://127.0.0.1"
            };
        }),
        invokeCandidate
    });

    const session = new LauncherSession(bridge, {
        onDeactivate: () =>
        {},
        onSearchCommitted: async () =>
        {}
    });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(11);
        });
        assert.ok(channel);
        const result = _searchResult({
            actions: [{
                id: "execute",
                title: "Empty Trash",
                style: "destructive",
                enabled: true,
                allow_default_execution: false,
                confirmation_title: "Empty Trash?",
                confirmation_description: "Permanent action.",
                confirmation_skippable: true,
                group: null
            }]
        });
        await session.publishQuery("trash");
        await channel(_rootSnapshot({
            sessionId: 11,
            requestId: 1,
            revision: 2,
            resultRevision: 2,
            query: "trash",
            results: [result],
            totalResults: 1
        }));
        harness.confirmAction.mockResolvedValueOnce({ confirmed: true, skipFutureConfirmation: true });
        await session.invokeCandidate(result, "execute", "default", false);
        expect(harness.confirmAction).toHaveBeenCalledWith(
            expect.objectContaining({ skipOption: expect.objectContaining({ label: expect.any(Function) }) })
        );
        expect(invokeCandidate).toHaveBeenCalledWith({
            sessionId: 11,
            requestId: 1,
            resultRevision: 2,
            extensionId: "com.example.test",
            entryId: "entry-1",
            actionId: "execute",
            invocation: "confirmed",
            disableConfirmation: true
        });
    }
    finally
    {
        dispose();
    }
});

function _preparedResources(identity: string): PreparedResources
{
    return {
        identity,
        defaultLocale: "en",
        locales: {
            en: { sources: ["title = Example\n"], contracts: {} }
        }
    };
}

function _searchResult(overrides: { actions?: Action[]; } = {}): SearchResult
{
    return {
        kind: "Extension",
        entryType: "action",
        extensionId: "com.example.test",
        instanceId: 1,
        entryId: "entry-1",
        actionId: overrides.actions?.[0]?.id ?? "open",
        resourceScope: null,
        title: "Empty Trash",
        subtitle: null,
        icon: { kind: "symbol", name: "trash" },
        actions: overrides.actions ?? []
    };
}

function _rootSnapshot(overrides: Partial<RootSearchSnapshot>): RootSearchSnapshot
{
    return {
        navigation: { revision: 0, routeIds: [], current: null, error: null },
        sessionId: 11,
        localization: { preference: "en", locale: "en", revision: 1 },
        requestId: 0,
        revision: 1,
        query: "",
        results: [],
        resultRevision: 1,
        resultOffset: 0,
        totalResults: 0,
        phase: "ready",
        error: null,
        textInvalidations: [],
        pendingExtensions: [],
        warnings: [],
        ...overrides
    };
}

function _stubBridge(overrides: Partial<NanikaBridge>): NanikaBridge
{
    return {
        readResources: vi.fn(),
        readConfigurationMenu: vi.fn(),
        invokeConfigurationMenu: vi.fn(),
        readText: vi.fn(),
        readSource: vi.fn(),
        readKeyboardLayout: vi.fn().mockResolvedValue({}),
        readContextMenu: vi.fn().mockResolvedValue([]),
        invokeContextMenu: vi.fn().mockResolvedValue(null),
        openSession: vi.fn(),
        closeSession: vi.fn().mockResolvedValue(undefined),
        readStartupDiagnostic: vi.fn(),
        readResults: vi.fn().mockResolvedValue(undefined),
        publishQuery: vi.fn().mockResolvedValue(undefined),
        invokeCandidate: vi.fn().mockResolvedValue(1),
        viewEvent: vi.fn().mockResolvedValue({ viewRevision: 1, navigationRevision: 1 }),
        pickComposerFiles: vi.fn().mockResolvedValue([]),
        openLocalFile: vi.fn().mockResolvedValue(undefined),
        subscribeComposerDrops: vi.fn(() => () =>
        {}),
        dismissLauncher: vi.fn().mockResolvedValue(undefined),
        openSettings: vi.fn().mockResolvedValue(undefined),
        ...overrides
    };
}
