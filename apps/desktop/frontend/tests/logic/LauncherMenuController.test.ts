import { expect, test, vi } from "vitest";

const harness = vi.hoisted(() =>
{
    const subscribers = new Set<(activity: { focused: boolean; visible: boolean; }) => void>();
    return {
        confirmAction: vi.fn<() => Promise<{ confirmed: boolean; skipFutureConfirmation: boolean; }>>()
            .mockResolvedValue({ confirmed: true, skipFutureConfirmation: false }),
        uiActivity: {
            subscribe(listener: (activity: { focused: boolean; visible: boolean; }) => void): () => void
            {
                subscribers.add(listener);
                listener({ visible: true, focused: true });
                return () =>
                {
                    subscribers.delete(listener);
                };
            }
        }
    };
});

vi.mock("../../src/ui/activity", () => ({ uiActivity: harness.uiActivity }));
vi.mock("../../src/ui/confirmation", () => ({ confirmAction: harness.confirmAction }));

import { localization } from "../../src/localization/state.svelte";
import { LauncherMenuController } from "../../src/logic/LauncherMenuController.svelte";
import { LauncherSession } from "../../src/logic/LauncherSession.svelte";

import type { NanikaBridge } from "../../src/bridge/NanikaBridge";
import type { Action } from "../../src/generated/Action";
import type { ExtensionViewSnapshot } from "../../src/generated/ExtensionViewSnapshot";

test("app and configuration menus resolve sections dynamically for any locale and honor confirmation", async () =>
{
    const invokeConfigurationMenu = vi.fn().mockResolvedValue(undefined);
    const bridge: NanikaBridge = {
        readResources: vi.fn(),
        readConfigurationMenu: vi.fn().mockResolvedValue({
            revision: 1,
            groups: [{
                id: "danger",
                title: "Danger",
                items: [{
                    kind: "action",
                    action: {
                        id: "reset",
                        title: "Reset",
                        style: "destructive",
                        enabled: true,
                        allow_default_execution: false,
                        confirmation_title: "Reset all?",
                        confirmation_description: "Cannot undo.",
                        group: null
                    }
                }]
            }]
        }),
        invokeConfigurationMenu,
        readText: vi.fn(),
        readSource: vi.fn(),
        readKeyboardLayout: vi.fn().mockResolvedValue({}),
        readContextMenu: vi.fn().mockResolvedValue([]),
        invokeContextMenu: vi.fn().mockResolvedValue(null),
        openSession: vi.fn<NanikaBridge["openSession"]>(async () => ({
            sessionId: 3,
            version: "0.1.0",
            localization: { preference: "en", locale: "en", revision: 1 },
            platform: "macos",
            maxQueryChars: 128,
            resourceOrigin: "http://127.0.0.1"
        })),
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
        openSettings: vi.fn().mockResolvedValue(undefined)
    };

    const session = new LauncherSession(bridge, { onSearchCommitted: async () => Promise.resolve() });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(3);
        });

        const menus = new LauncherMenuController(session, () => true);
        await menus.showAppMenu(undefined);
        expect(menus.open).toBe(true);
        expect(menus.sections?.[0]?.items[0]?.title).toBe("Settings");

        // Switching active locale updates computed sections dynamically without rebuilding menus.
        localization.accept(3, { preference: "zh-Hans", locale: "zh-Hans", revision: 2 });
        expect(menus.sections?.[0]?.items[0]?.title).toBe("设置");

        // Close freezes the localized label while the exit transition completes.
        menus.close();
        expect(menus.open).toBe(false);
        localization.accept(3, { preference: "en", locale: "en", revision: 3 });
        expect(menus.sections?.[0]?.items[0]?.title).toBe("设置");
        menus.clearIfClosed();

        // Configuration menu route verification + confirmation path.
        const extension: ExtensionViewSnapshot = {
            routeId: 9,
            extensionId: "com.example.ext",
            extensionName: "Example",
            extensionIconUrl: "ext.png",
            instanceId: 4,
            generation: 1,
            viewId: "list",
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
        await session.updateRootSearch({
            sessionId: 3,
            localization: { preference: "en", locale: "en", revision: 4 },
            requestId: 0,
            revision: 10,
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
            navigation: { revision: 5, routeIds: [9], current: extension, error: null }
        });

        await menus.showAppMenu(undefined, extension);
        expect(menus.open).toBe(true);
        await menus.invoke("action:reset");
        expect(harness.confirmAction).toHaveBeenCalledTimes(1);
        expect(invokeConfigurationMenu).toHaveBeenCalledWith(
            { sessionId: 3, routeId: 9, instanceId: 4 },
            { kind: "action", id: "reset", confirmed: true }
        );
    }
    finally
    {
        dispose();
    }
});

test("stale context menu responses are discarded when superseded by close or focus loss", async () =>
{
    let focused = true;
    const pendingRead = Promise.withResolvers<Action[]>();
    const bridge: NanikaBridge = {
        readResources: vi.fn(),
        readConfigurationMenu: vi.fn(),
        invokeConfigurationMenu: vi.fn(),
        readText: vi.fn(),
        readSource: vi.fn(),
        readKeyboardLayout: vi.fn().mockResolvedValue({}),
        readContextMenu: vi.fn().mockImplementation(async () => pendingRead.promise),
        invokeContextMenu: vi.fn().mockResolvedValue(null),
        openSession: vi.fn<NanikaBridge["openSession"]>(async () => ({
            sessionId: 5,
            version: "0.1.0",
            localization: { preference: "en", locale: "en", revision: 1 },
            platform: "macos",
            maxQueryChars: 128,
            resourceOrigin: "http://127.0.0.1"
        })),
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
        openSettings: vi.fn().mockResolvedValue(undefined)
    };

    const session = new LauncherSession(bridge, { onSearchCommitted: async () => Promise.resolve() });
    const dispose = session.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(session.application?.sessionId).toBe(5);
        });
        const menus = new LauncherMenuController(session, () => focused);
        const opening = menus.showContextMenu(
            { kind: "search", requestId: 1, resultRevision: 1, extensionId: "a", entryId: "b" },
            [10, 20]
        );
        focused = false;
        menus.close();
        pendingRead.resolve([{
            id: "open",
            title: "Open",
            style: "secondary",
            enabled: true,
            allow_default_execution: true,
            group: null
        }]);
        await opening;
        expect(menus.open).toBe(false);
        expect(menus.contextMenu).toBeNull();
    }
    finally
    {
        dispose();
    }
});
