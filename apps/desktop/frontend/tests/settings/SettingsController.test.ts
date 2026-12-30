import { expect, test, vi } from "vitest";

import { configurationProperty } from "../../fixtures/configuration";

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
import type { ExtensionLifecycle } from "../../src/generated/ExtensionLifecycle";
import type { SettingsApplicationUpdate } from "../../src/generated/SettingsApplicationUpdate";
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
        resourceOrigin: "http://localhost",
        general: {
            formatVersion: 1,
            launcherShortcut: "Alt+Space",
            theme: "system",
            language: "en",
            hideOnBlur: true
        },
        shortcutError: { kind: "host", code: "shortcutRegistrationFailed" },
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
            commands: [],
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
        saveHost: vi.fn().mockResolvedValue({
            values: snapshot.general,
            saved: snapshot.general,
            effective: snapshot.general,
            error: null
        }),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled,
        invokeAction: vi.fn().mockResolvedValue(undefined),
        save: vi.fn(),
        saveCommandPreference: vi.fn(),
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
        expect(controller.host?.errors.get("launcherShortcut")).toEqual(snapshot.shortcutError);
        expect(controller.host?.effective).toBeNull();
        expect(bridge.saveHost).not.toHaveBeenCalled();
        await controller.host?.change("launcherShortcut", "Alt+Space");
        expect(bridge.saveHost).toHaveBeenCalledWith({ key: "launcherShortcut", value: "Alt+Space" });
        expect(controller.host?.errors.has("launcherShortcut")).toBe(false);
        expect(controller.host?.effective).toEqual(snapshot.general);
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
            configurationError: null,
            commands: []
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
        saveCommandPreference: vi.fn(),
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
        saveCommandPreference: vi.fn(),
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

test("field save errors stay inline without setting notification banner, and transient operationPending retries succeed", async () =>
{
    let handlers: SettingsSessionHandlers | undefined;
    let saveAttempts = 0;
    let invokeAttempts = 0;
    const savedConfiguration = {
        extensionId: "com.example.ext",
        revision: 1,
        values: { proxy: "" },
        saved: { proxy: "" },
        effective: { proxy: "" },
        contribution: {
            title: "Example",
            properties: {
                proxy: configurationProperty({
                    title: "Proxy",
                    description: null,
                    type: "string",
                    default: "",
                    persistence: "afterApply",
                    maxLength: 2048,
                    properties: {},
                    required: []
                })
            },
            actions: [],
            quickMenu: []
        }
    };
    const snapshot: SettingsSnapshot = {
        sessionId: 42,
        platform: "macos",
        localization: { preference: "en", locale: "en", revision: 1 },
        navigation: { revision: 1, extensionId: "com.example.ext" },
        lifecycleRevision: 1,
        maximized: false,
        version: "0.1.0",
        resourceOrigin: "http://localhost",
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
            commands: [],
            configuration: savedConfiguration,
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
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockRejectedValue({ kind: "host", code: "extensionRegistrySaveFailed" }),
        invokeAction: vi.fn(async () =>
        {
            invokeAttempts += 1;
            if (invokeAttempts === 1)
            {
                throw Object.assign(new Error("Operation pending"), { kind: "host", code: "operationPending" });
            }
        }),
        save: vi.fn(async ({ value }) =>
        {
            saveAttempts += 1;
            if (saveAttempts === 1)
            {
                throw Object.assign(new Error("Operation pending"), { kind: "host", code: "operationPending" });
            }
            if (value === "fail")
            {
                return {
                    extensionId: "com.example.ext",
                    requestId: saveAttempts,
                    key: "proxy",
                    result: {
                        status: "failed" as const,
                        error: {
                            code: "rejected" as const,
                            cause: { kind: "host" as const, code: "invalidConfiguration" as const }
                        }
                    }
                };
            }
            return {
                extensionId: "com.example.ext",
                requestId: saveAttempts,
                key: "proxy",
                result: {
                    status: "completed" as const,
                    revision: saveAttempts,
                    values: { proxy: value },
                    saved: { proxy: value },
                    effective: { proxy: value },
                    error: null
                }
            };
        }),
        saveCommandPreference: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(controller.loading).toBe(false);
        });
        expect(handlers).toBeDefined();
        await controller.selectedState?.change("proxy", "http://127.0.0.1:7890");
        expect(saveAttempts).toBe(2);
        expect(controller.selectedState?.saved.proxy).toBe("http://127.0.0.1:7890");
        expect(controller.notification).toBeNull();

        await controller.selectedState?.change("proxy", "fail");
        expect(controller.selectedState?.errors.has("proxy")).toBe(true);
        expect(controller.notification).toBeNull();

        await controller.invokeAction({
            extensionId: "com.example.ext",
            instanceId: 1,
            actionId: "test",
            confirmed: false
        });
        expect(invokeAttempts).toBe(2);

        await controller.setEnabled("com.example.ext", false);
        expect(controller.notification).toMatchObject({ kind: "host", code: "extensionRegistrySaveFailed" });
        await controller.selectPage("general", { kind: "page" });
        expect(controller.notification).toBeNull();

        controller.notify({ kind: "host", code: "extensionRegistrySaveFailed" });
        handlers?.onClose();
        expect(controller.notification).toBeNull();
    }
    finally
    {
        dispose();
    }
});

test("controller serializes extension save and action per extension and aborts retry timers on dispose", async () =>
{
    const order: string[] = [];
    const saveGate = Promise.withResolvers<undefined>();
    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        read: vi.fn(async () => ({
            sessionId: 33,
            platform: "macos" as const,
            localization: { preference: "en" as const, locale: "en" as const, revision: 1 },
            navigation: { revision: 1, extensionId: "com.example.ext" },
            lifecycleRevision: 1,
            maximized: false,
            version: "0.1.0",
            resourceOrigin: "http://localhost",
            general: {
                formatVersion: 1 as const,
                launcherShortcut: "Alt+Space",
                theme: "system" as const,
                language: "en" as const,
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
                state: "ready" as const,
                instanceId: 1,
                lifecycleError: null,
                configurationError: null,
                commands: [],
                application: null,
                configuration: {
                    revision: 1,
                    extensionId: "com.example.ext",
                    values: { proxy: "" },
                    saved: { proxy: "" },
                    effective: { proxy: "" },
                    contribution: {
                        actions: [],
                        quickMenu: [],
                        title: "Example",
                        properties: {
                            proxy: configurationProperty({
                                type: "string",
                                title: "Proxy",
                                description: null,
                                default: "",
                                maxLength: 512,
                                properties: {},
                                required: [],
                                persistence: "beforeApply"
                            })
                        }
                    }
                }
            }]
        })),
        search: vi.fn().mockResolvedValue([]),
        ready: vi.fn().mockResolvedValue(false),
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockResolvedValue(undefined),
        invokeAction: vi.fn(async () =>
        {
            order.push("action:start");
            throw Object.assign(new Error("Operation pending"), { kind: "host", code: "operationPending" });
        }),
        save: vi.fn(async ({ value }) =>
        {
            order.push("save:start");
            await saveGate.promise;
            order.push("save:end");
            return {
                extensionId: "com.example.ext",
                requestId: 1,
                key: "proxy",
                result: {
                    status: "completed" as const,
                    revision: 2,
                    values: { proxy: value },
                    saved: { proxy: value },
                    effective: { proxy: value },
                    error: null
                }
            };
        }),
        saveCommandPreference: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    await vi.waitFor(() =>
    {
        expect(controller.loading).toBe(false);
    });
    const state = controller.selectedState;
    expect(state).toBeDefined();
    if (!state)
    {
        return;
    }
    const savePromise = state.change("proxy", "http://127.0.0.1:8888");
    await vi.waitFor(() =>
    {
        expect(order).toEqual(["save:start"]);
    });
    const actionPromise = controller.invokeAction({
        extensionId: "com.example.ext",
        instanceId: 1,
        actionId: "test",
        confirmed: false
    });
    await Promise.resolve();
    expect(order).toEqual(["save:start"]);
    saveGate.resolve(undefined);
    await savePromise;
    await vi.waitFor(() =>
    {
        expect(order).toEqual(["save:start", "save:end", "action:start"]);
    });
    dispose();
    await expect(actionPromise).rejects.toMatchObject({ name: "AbortError" });
});

test("inline property action state survives page navigation and drops stale completions after instance change", async () =>
{
    let lifecycleHandler: ((revision: number, updates: ExtensionLifecycle[]) => Promise<void> | void) | undefined;
    const actionGate = Promise.withResolvers<undefined>();
    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        ready: vi.fn().mockResolvedValue(false),
        read: vi.fn<SettingsHostBridge["read"]>(async handlers =>
        {
            lifecycleHandler = handlers.onLifecycle;
            return {
                sessionId: 1,
                platform: "macos" as const,
                customControls: false,
                maximized: false,
                windowError: null,
                navigation: { revision: 1, extensionId: "com.example.ext" },
                lifecycleRevision: 1,
                resourceOrigin: "http://localhost",
                localization: { preference: "en" as const, locale: "en" as const, revision: 1 },
                general: {
                    formatVersion: 1 as const,
                    launcherShortcut: "Alt+Space",
                    theme: "system" as const,
                    language: "en" as const,
                    hideOnBlur: true
                },
                generalSections: [],
                version: "0.1.0",
                extensions: [{
                    id: "com.example.ext",
                    name: "Example",
                    icon: "puzzle",
                    iconUrl: "icon.png",
                    enabled: true,
                    state: "ready" as const,
                    pending: false,
                    instanceId: 1,
                    lifecycleError: null,
                    configurationError: null,
                    commands: [],
                    application: null,
                    configuration: {
                        extensionId: "com.example.ext",
                        revision: 1,
                        values: { proxy: "http://127.0.0.1:8888" },
                        saved: { proxy: "http://127.0.0.1:8888" },
                        effective: { proxy: "http://127.0.0.1:8888" },
                        contribution: {
                            title: "Example",
                            properties: {
                                proxy: configurationProperty({
                                    type: "string",
                                    title: "Proxy",
                                    description: null,
                                    default: "",
                                    persistence: "afterApply",
                                    properties: {},
                                    required: []
                                })
                            },
                            actions: [],
                            quickMenu: []
                        }
                    }
                }]
            };
        }),
        search: vi.fn().mockResolvedValue([]),
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockResolvedValue(undefined),
        invokeAction: vi.fn(async () =>
        {
            await actionGate.promise;
        }),
        save: vi.fn(),
        saveCommandPreference: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    await vi.waitFor(() =>
    {
        expect(controller.loading).toBe(false);
    });
    const runPromise = controller.invokeInlinePropertyAction("com.example.ext", "proxy", "probe");
    expect(controller.inlinePropertyAction("com.example.ext", "proxy")?.phase).toBe("running");

    // Switching pages preserves controller-owned running state.
    await controller.selectPage("general", { kind: "page" });
    expect(controller.inlinePropertyAction("com.example.ext", "proxy")?.phase).toBe("running");

    // Restarting the extension invalidates the in-flight instance authority and clears stale completion.
    await lifecycleHandler?.(2, [{
        id: "com.example.ext",
        name: "Example",
        icon: "puzzle",
        iconUrl: "icon.png",
        enabled: true,
        state: "ready",
        pending: false,
        instanceId: 2,
        lifecycleError: null,
        configurationError: null,
        commands: [],
        configuration: null
    }]);
    actionGate.resolve(undefined);
    await runPromise;
    expect(controller.inlinePropertyAction("com.example.ext", "proxy")).toBeUndefined();
    dispose();
});

test("resumed in-flight configuration application serializes before subsequent invokeAction", async () =>
{
    let updateHandler: ((update: SettingsApplicationUpdate) => Promise<void> | void) | undefined;
    const order: string[] = [];
    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        ready: vi.fn().mockResolvedValue(false),
        read: vi.fn<SettingsHostBridge["read"]>(async handlers =>
        {
            updateHandler = handlers.onUpdate;
            return {
                sessionId: 1,
                platform: "macos" as const,
                customControls: false,
                maximized: false,
                windowError: null,
                navigation: { revision: 1, extensionId: "com.example.ext" },
                lifecycleRevision: 1,
                resourceOrigin: "http://localhost",
                localization: { preference: "en" as const, locale: "en" as const, revision: 1 },
                general: {
                    formatVersion: 1 as const,
                    launcherShortcut: "Alt+Space",
                    theme: "system" as const,
                    language: "en" as const,
                    hideOnBlur: true
                },
                generalSections: [],
                version: "0.1.0",
                extensions: [{
                    id: "com.example.ext",
                    name: "Example",
                    icon: "puzzle",
                    iconUrl: "icon.png",
                    enabled: true,
                    state: "ready" as const,
                    pending: false,
                    instanceId: 1,
                    lifecycleError: null,
                    configurationError: null,
                    commands: [],
                    application: {
                        extensionId: "com.example.ext",
                        requestId: 10,
                        key: "proxy",
                        result: {
                            status: "running" as const,
                            progress: null
                        }
                    },
                    configuration: {
                        extensionId: "com.example.ext",
                        revision: 1,
                        values: { proxy: "" },
                        saved: { proxy: "" },
                        effective: { proxy: "" },
                        contribution: {
                            title: "Example",
                            properties: {
                                proxy: configurationProperty({
                                    type: "string",
                                    title: "Proxy",
                                    description: null,
                                    default: "",
                                    persistence: "beforeApply",
                                    properties: {},
                                    required: []
                                })
                            },
                            actions: [],
                            quickMenu: []
                        }
                    }
                }]
            };
        }),
        search: vi.fn().mockResolvedValue([]),
        windowAction: vi.fn().mockResolvedValue(undefined),
        saveHost: vi.fn(),
        recordShortcut: vi.fn().mockResolvedValue(true),
        listenShortcut: vi.fn(() => () =>
        {}),
        readStartup: vi.fn().mockResolvedValue("disabled"),
        setStartup: vi.fn().mockResolvedValue("enabled"),
        setEnabled: vi.fn().mockResolvedValue(undefined),
        invokeAction: vi.fn(async () =>
        {
            order.push("action");
        }),
        save: vi.fn(),
        saveCommandPreference: vi.fn(),
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    await vi.waitFor(() =>
    {
        expect(controller.loading).toBe(false);
    });
    const actionPromise = controller.invokeAction({
        extensionId: "com.example.ext",
        instanceId: 1,
        actionId: "probe",
        confirmed: false
    });
    await Promise.resolve();
    expect(order).toEqual([]);

    order.push("resume:complete");
    await updateHandler?.({
        extensionId: "com.example.ext",
        requestId: 10,
        key: "proxy",
        result: {
            status: "completed",
            revision: 2,
            values: { proxy: "" },
            saved: { proxy: "" },
            effective: { proxy: "" },
            error: null
        }
    });
    await actionPromise;
    expect(order).toEqual(["resume:complete", "action"]);
    dispose();
});

test("saveCommandPreference updates the matching command and records inline errors on failure", async () =>
{
    const initialCommand = {
        command: "trash.empty",
        title: "Empty Trash",
        description: "Delete items in Trash",
        style: "destructive" as const,
        confirmable: true,
        enabled: true,
        requireConfirmation: true
    };
    const updatedCommand = { ...initialCommand, requireConfirmation: false };
    const saveCommandPreference = vi
        .fn()
        .mockResolvedValueOnce(updatedCommand)
        .mockRejectedValueOnce({ kind: "host", code: "preferencesSaveFailed" });
    const bridge: SettingsHostBridge = {
        readResources: vi.fn(),
        read: vi.fn(async () => ({
            sessionId: 77,
            platform: "macos" as const,
            localization: { preference: "en" as const, locale: "en" as const, revision: 1 },
            navigation: { revision: 1, extensionId: "com.example.system" },
            lifecycleRevision: 1,
            maximized: false,
            version: "0.1.0",
            resourceOrigin: "http://localhost",
            general: {
                formatVersion: 1 as const,
                launcherShortcut: "Alt+Space",
                theme: "system" as const,
                language: "en" as const,
                hideOnBlur: true
            },
            generalSections: [],
            extensions: [{
                id: "com.example.system",
                name: "System",
                icon: "puzzle",
                iconUrl: "icon.png",
                enabled: true,
                pending: false,
                state: "ready" as const,
                instanceId: 1,
                lifecycleError: null,
                configurationError: null,
                commands: [initialCommand],
                configuration: null,
                application: null
            }]
        })),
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
        saveCommandPreference,
        pickDirectory: vi.fn().mockResolvedValue(null)
    };

    const controller = new SettingsController(bridge);
    const dispose = controller.mount();
    try
    {
        await vi.waitFor(() =>
        {
            expect(controller.loading).toBe(false);
        });

        await controller.saveCommandPreference("com.example.system", "trash.empty", {
            requireConfirmation: false
        });
        expect(saveCommandPreference).toHaveBeenCalledWith({
            extensionId: "com.example.system",
            command: "trash.empty",
            requireConfirmation: false
        });
        expect(controller.selected?.commands[0]).toEqual(updatedCommand);
        expect(controller.busyCommandsFor("com.example.system").size).toBe(0);
        expect(controller.commandErrorsFor("com.example.system").size).toBe(0);

        await controller.saveCommandPreference("com.example.system", "trash.empty", {
            enabled: false
        });
        expect(controller.selected?.commands[0]).toEqual(updatedCommand);
        expect(controller.commandErrorsFor("com.example.system").get("trash.empty")).toMatchObject({
            kind: "host",
            code: "preferencesSaveFailed"
        });
        expect(controller.busyCommandsFor("com.example.system").size).toBe(0);
        expect(controller.notification).toBeNull();
    }
    finally
    {
        dispose();
    }
});
