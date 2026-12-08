import { expect, test, vi } from "vitest";

const harness = vi.hoisted(() =>
{
    const subscribers = new Set<(activity: { focused: boolean; visible: boolean; }) => void>();
    return {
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

import { localization } from "../../src/localization/state.svelte";
import { SettingsController } from "../../src/settings/SettingsController.svelte";

import type { SettingsHostBridge } from "../../src/bridge/SettingsHostBridge";
import type { SettingsSessionHandlers } from "../../src/bridge/SettingsSessionHandlers";
import type { SettingsSnapshot } from "../../src/generated/SettingsSnapshot";

test("controller loads session, tracks progress/localization updates, and maps errors cleanly", async () =>
{
    let handlers: SettingsSessionHandlers | undefined;
    const windowAction = vi.fn().mockRejectedValue(new Error("Close refused"));
    const setEnabled = vi.fn().mockRejectedValue({ kind: "host", code: "extensionRegistrySaveFailed" });
    const snapshot: SettingsSnapshot = {
        sessionId: 21,
        platform: "windows",
        localization: { preference: "en", locale: "en", revision: 1 },
        navigation: { revision: 1, extensionId: "com.example.ext" },
        lifecycleRevision: 1,
        maximized: true,
        version: "0.1.0",
        general: {
            formatVersion: 1,
            launcherShortcut: "Alt+Space",
            theme: "system",
            language: "en",
            hideOnBlur: true
        },
        generalSections: [],
        extensions: [{
            id: "com.example.ext",
            name: "Example",
            icon: "puzzle",
            iconUrl: "icon.png",
            enabled: true,
            pending: false,
            state: "ready",
            instanceId: 1,
            lifecycleError: null,
            configurationError: null,
            configuration: null,
            application: null
        }]
    };

    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        read: vi.fn(async passed =>
        {
            handlers = passed;
            return structuredClone(snapshot);
        }),
        search: vi.fn().mockResolvedValue([]),
        ready: vi.fn().mockResolvedValue(true),
        windowAction,
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled,
        invokeAction: vi.fn().mockResolvedValue(undefined),
        save: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const onReveal = vi.fn().mockReturnValue(true);
    const controller = new SettingsController(bridge);
    const dispose = controller.mount({ onReveal });
    try
    {
        await vi.waitFor(() =>
        {
            expect(controller.loading).toBe(false);
            expect(controller.customControls).toBe(true);
        });
        expect(controller.maximized).toBe(true);
        expect(controller.searchShortcut).toBe("Control+F");
        expect(controller.selection).toBe("com.example.ext");
        expect(controller.selected?.name).toBe("Example");

        handlers?.onLocalization(21, { preference: "zh-Hans", locale: "zh-Hans", revision: 2 });
        expect(localization.locale).toBe("zh-Hans");
        await vi.waitFor(() =>
        {
            expect(controller.host?.saved.language).toBe("zh-Hans");
        });

        await controller.setEnabled("com.example.ext", false);
        expect(controller.notification).toMatchObject({ kind: "host", code: "extensionRegistrySaveFailed" });
        controller.clearNotification();
        expect(controller.notification).toBeNull();

        controller.windowAction({ kind: "close" });
        await vi.waitFor(() =>
        {
            expect(controller.windowError).toMatchObject({ kind: "host", code: "windowCloseFailed" });
        });

        await handlers?.onLifecycle(2, [{
            id: "com.example.ext",
            name: "Renamed Example",
            icon: "puzzle",
            iconUrl: "icon.png",
            configuration: null,
            enabled: false,
            pending: false,
            state: "disabled",
            instanceId: null,
            lifecycleError: null,
            configurationError: null
        }]);
        expect(controller.selected?.name).toBe("Renamed Example");
        expect(controller.selected?.enabled).toBe(false);
    }
    finally
    {
        dispose();
    }
});

test("failed load skips post-load selection/search refresh and unmount cancels presentationLoader", async () =>
{
    const search = vi.fn().mockResolvedValue([]);
    const pendingPrepare = Promise.withResolvers<never>();
    const readResources = vi.fn().mockImplementation(async () => pendingPrepare.promise);
    const bridge: SettingsHostBridge = {
        readResources,
        read: vi.fn().mockRejectedValue({ kind: "host", code: "settingsReadFailed" }),
        search,
        ready: vi.fn().mockResolvedValue(true),
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockResolvedValue(undefined),
        invokeAction: vi.fn().mockResolvedValue(undefined),
        save: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    await vi.waitFor(() =>
    {
        expect(controller.loading).toBe(false);
    });
    expect(controller.loadError).toMatchObject({ kind: "host", code: "settingsReadFailed" });
    expect(controller.selection).toBe("general");
    expect(search).not.toHaveBeenCalled();

    const loadingResources = controller.presentationLoader.run(async () => pendingPrepare.promise);
    expect(controller.presentationLoader.preparing).toBe(true);
    dispose();
    expect(controller.presentationLoader.preparing).toBe(false);
    pendingPrepare.reject(new Error("unmounted"));
    expect(await loadingResources).toBe(false);
});

test("ignores late load resolution or rejection after controller disposal", async () =>
{
    const pendingRead = Promise.withResolvers<never>();
    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        read: vi.fn().mockImplementation(async () => pendingRead.promise),
        search: vi.fn().mockResolvedValue([]),
        ready: vi.fn().mockResolvedValue(true),
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockResolvedValue(undefined),
        invokeAction: vi.fn().mockResolvedValue(undefined),
        save: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    dispose();
    pendingRead.reject({ kind: "host", code: "settingsReadFailed" });
    await vi.waitFor(() =>
    {
        expect(controller.loading).toBe(false);
    });
    expect(controller.loadError).toBeNull();
});
