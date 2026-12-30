import { Channel } from "@tauri-apps/api/core";

import { invokeCommand } from "./invokeCommand";
import { hostSettingsFailure } from "../settings/host-settings-errors";

import type { SettingsHostBridge } from "./SettingsHostBridge";
import type { SettingsSessionHandlers } from "./SettingsSessionHandlers";
import type { HostSettingsChange } from "../generated/HostSettingsChange";
import type { LauncherPreferences } from "../generated/LauncherPreferences";
import type { SaveSettingsRequest } from "../generated/SaveSettingsRequest";
import type { SettingsApplicationUpdate } from "../generated/SettingsApplicationUpdate";
import type { SettingsEvent } from "../generated/SettingsEvent";
import type { SettingsSearchEntry } from "../generated/SettingsSearchEntry";
import type { SettingsWriteResult } from "../generated/SettingsWriteResult";

// A retained Settings WebView owns one channel, including across native closes.
let updates: Channel<SettingsEvent> | undefined;
let subscribed = false;
let subscribing: Promise<unknown> | undefined;
let onShortcut: (() => void) | undefined;

export const settingsBridge: SettingsHostBridge = {
    readResources: async request => invokeCommand("read_localization_resources", { request }),
    read: async ({
        onUpdate,
        onClose,
        onWindowState,
        onError,
        onLifecycle,
        onNavigate,
        onLocalization
    }: SettingsSessionHandlers) =>
    {
        while (subscribing)
        {
            await subscribing.catch(() =>
            {});
        }
        const subscribe = !subscribed;
        const handler = (event: SettingsEvent): void =>
        {
            try
            {
                if (event.type === "closed")
                {
                    onClose();
                }
                else if (event.type === "windowState")
                {
                    onWindowState(event.maximized);
                }
                else if (event.type === "shortcutPressed")
                {
                    onShortcut?.();
                }
                else if (event.type === "navigation")
                {
                    onNavigate(event.navigation);
                }
                else if (event.type === "localization")
                {
                    onLocalization(event.sessionId, event.localization);
                }
                else if (event.type === "lifecycle")
                {
                    void Promise.resolve(onLifecycle(event.revision, event.extensions)).then(async () =>
                    {
                        if (event.deliveryId !== undefined)
                        {
                            await invokeCommand("acknowledge_settings_delivery", { deliveryId: event.deliveryId });
                        }
                    }).catch(onError);
                    return;
                }
                else
                {
                    void Promise.resolve(onUpdate(event.update)).then(async () =>
                    {
                        if (event.deliveryId !== undefined)
                        {
                            await invokeCommand("acknowledge_settings_delivery", { deliveryId: event.deliveryId });
                        }
                    }).catch(onError);
                    return;
                }
                if ("deliveryId" in event && event.deliveryId !== undefined)
                {
                    void invokeCommand("acknowledge_settings_delivery", { deliveryId: event.deliveryId }).catch(
                        onError
                    );
                }
            }
            catch (error)
            {
                onError(error);
            }
        };
        if (subscribe)
        {
            const channel = updates ?? new Channel<SettingsEvent>();
            updates = channel;
            const previousHandler = channel.onmessage;
            channel.onmessage = handler;
            const attempt = invokeCommand("read_settings", { updates: channel }).then(
                snapshot =>
                {
                    subscribed = true;
                    return snapshot;
                },
                (error: unknown) =>
                {
                    channel.onmessage = previousHandler;
                    throw error;
                }
            );
            subscribing = attempt;
            try
            {
                return await attempt;
            }
            finally
            {
                if (subscribing === attempt)
                {
                    subscribing = undefined;
                }
            }
        }
        const snapshot = await invokeCommand("read_settings", { updates: null });
        if (updates)
        {
            updates.onmessage = handler;
        }
        return snapshot;
    },
    search: async (query: string): Promise<SettingsSearchEntry[]> =>
    {
        const results = new Channel<SettingsSearchEntry[]>();
        const delivery = new Promise<SettingsSearchEntry[]>(resolve =>
        {
            results.onmessage = resolve;
        });
        // The invoke acknowledges transport work; only the window-bound Channel supplies results.
        await invokeCommand("search_settings", { query, results });
        return await delivery;
    },
    ready: async () => invokeCommand("settings_ready"),
    windowAction: async action => invokeCommand("settings_window_action", { action }),
    saveHost: async (request: HostSettingsChange): Promise<SettingsWriteResult<LauncherPreferences>> =>
    {
        try
        {
            const result = await invokeCommand("save_host_settings", { request });
            return { ...result, error: result.error ? hostSettingsFailure(result.error) : null };
        }
        catch (error)
        {
            throw Object.assign(new Error("Host preference completion unavailable."), hostSettingsFailure(error));
        }
    },
    recordShortcut: async recording => invokeCommand("set_shortcut_recording", { recording }),
    listenShortcut: handler =>
    {
        onShortcut = handler;
        return () =>
        {
            if (onShortcut === handler)
            {
                onShortcut = undefined;
            }
        };
    },
    readStartup: async () => invokeCommand("read_startup"),
    setStartup: async enabled => invokeCommand("set_startup", { enabled }),
    setEnabled: async (extensionId, enabled) => invokeCommand("set_extension_enabled", { extensionId, enabled }),
    invokeAction: async request => invokeCommand("invoke_settings_action", { request }),
    save: async (request: SaveSettingsRequest): Promise<SettingsApplicationUpdate> =>
        invokeCommand("save_settings", { request }),
    saveCommandPreference: async request => invokeCommand("save_command_preference", { request }),
    pickDirectory: async (extensionId, key) => invokeCommand("pick_settings_directory", { extensionId, key })
};
