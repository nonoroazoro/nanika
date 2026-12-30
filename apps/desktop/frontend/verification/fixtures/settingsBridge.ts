import { application } from "./application";
import { chat } from "./chat";
import { failFirstInvocation } from "./invocation";
import { initializationFailure } from "./lifecycle";
import {
    applicationResources,
    chatResources,
    chatScope,
    clipboardResources,
    clipboardScope,
    readFixtureResources
} from "./localization";
import { clipboard, configuration, currentConfiguration, settings } from "./settings";
import { hostResources } from "../../src/generated/host-resources";
import { ResourceSet } from "../../src/localization/ResourceSet";

import type { SettingsHostBridge } from "../../src/bridge/SettingsHostBridge";
import type { SettingsSessionHandlers } from "../../src/bridge/SettingsSessionHandlers";
import type { ConfigurationSaveError } from "../../src/generated/ConfigurationSaveError";
import type { SettingsSearchEntry } from "../../src/generated/SettingsSearchEntry";

export interface SettingsFixtureControls
{
    navigateSettings: (extensionId?: string) => void;
    changeSettingsLanguage: (locale: "en" | "zh-Hans") => Promise<void>;
    publishLifecycleFailure: (phase: "restarting" | "restartLimitReached") => Promise<void>;
    finishLifecycleFailure: () => void;
    finishSettingsProgress: (error?: "applicationFailure" | ConfigurationSaveError | null) => Promise<void>;
    publishForeignProgress: () => Promise<void>;
    failNextSettingsWrite: (code: "rejected" | "unconfirmed", hold?: boolean) => void;
    failNextProxyTest: (fail: boolean) => void;
    releaseSettingsWrite: () => void;
    setStartupReadFailure: (reject: boolean) => void;
}

/**
 * Create an isolated Settings verification bridge and control handles for one surface mount.
 * @param search URL query string selecting the fixture state and platform variant
 */
export function createSettingsFixtureBridge(search = location.search): {
    bridge: SettingsHostBridge;
    controls: SettingsFixtureControls;
}
{
    const parameters = new URLSearchParams(search);
    const variant = parameters.get("state");
    const activeExtension = variant === "chat" ? chat : clipboard;
    const activeScope = variant === "chat" ? chatScope : clipboardScope;
    const resources = new ResourceSet(variant === "chat" ? chatResources : clipboardResources);
    const activeContribution = activeExtension.configuration?.contribution ?? configuration;
    const host = new ResourceSet(hostResources);
    let revision = 1;
    let applicationUpdate: SettingsSessionHandlers["onUpdate"] | undefined;
    let windowUpdate: SettingsSessionHandlers["onWindowState"] | undefined;
    let localize: SettingsSessionHandlers["onLocalization"] | undefined;
    let navigate: SettingsSessionHandlers["onNavigate"] | undefined;
    let lifecycle: SettingsSessionHandlers["onLifecycle"] | undefined;
    if (variant === "language-layout")
    {
        settings.general.language = "en";
        settings.localization = { preference: "en", locale: "en", revision: 1 };
    }
    let rejectResourceRead = variant === "resource-error";
    if (variant === "resource-error")
    {
        settings.general.language = "zh-Hans";
        settings.localization = { preference: "zh-Hans", locale: "zh-Hans", revision: 1 };
    }
    let rejectLifecycleChange = false;
    if (variant === "preference-errors")
    {
        settings.shortcutError = { kind: "host", code: "shortcutRegistrationFailed" };
    }
    let rejectShortcutRecording = variant === "preference-errors";
    let rejectDirectoryPick = variant === "preference-errors";
    let rejectStartupRead = variant === "host-errors";
    let failProxyTest = false;
    let nextSettingsFailure: ConfigurationSaveError | null = null;
    let pendingSettingsWrite: { claimed: boolean; promise: Promise<void>; release: () => void; } | null = null;
    let finishLifecycleChange: (() => void) | undefined;

    const bridge: SettingsHostBridge = {
        readResources: async request =>
        {
            _hostCall("resources");
            if (rejectResourceRead)
            {
                rejectResourceRead = false;
                throw Object.assign(new Error("Fixture resource load is busy"), {
                    kind: "host",
                    code: "localizationBusy",
                    detail: "Original Settings resource <diagnostic>"
                });
            }
            return readFixtureResources(request.scope);
        },
        read: async handlers =>
        {
            _hostCall("settingsRead");
            applicationUpdate = handlers.onUpdate;
            windowUpdate = handlers.onWindowState;
            navigate = handlers.onNavigate;
            localize = handlers.onLocalization;
            lifecycle = handlers.onLifecycle;
            if (variant === "loading")
            {
                await new Promise(() =>
                {});
            }
            if (variant === "failure")
            {
                throw new Error("Fixture configuration unavailable");
            }
            if (variant === "progress")
            {
                return structuredClone({
                    ...settings,
                    navigation: { revision: 1, extensionId: application.id },
                    extensions: [application]
                });
            }
            if (variant === "chat")
            {
                return structuredClone({
                    ...settings,
                    navigation: { revision: 1, extensionId: chat.id },
                    extensions: [chat]
                });
            }
            return structuredClone({ ...settings, extensions: variant === "empty" ? [] : settings.extensions });
        },
        ready: async () =>
        {
            if (variant === "host-errors" && _hostCall("ready") === 1)
            {
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "settingsReadyFailed",
                    detail: "Original window update <diagnostic>"
                });
            }
            return parameters.get("platform") === "windows";
        },
        search: async query =>
        {
            if (_hostCall("search") === 1 && variant === "host-errors")
            {
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "settingsSearchFailed",
                    detail: "Original search <diagnostic>"
                });
            }
            const base = {
                pageId: activeExtension.id,
                pageTitle: activeExtension.name,
                pageResourceScope: activeScope
            };
            const entries: SettingsSearchEntry[] = [
                { ...base, target: { kind: "page" }, title: activeExtension.name, titleResourceScope: activeScope },
                { ...base, target: { kind: "enabled" }, title: { message: "settings-enable-extension-title" } },
                ...activeExtension.commands.map((command): SettingsSearchEntry => ({
                    ...base,
                    title: command.title,
                    groupTitle: { message: "settings-commands" },
                    titleResourceScope: activeScope,
                    target: { kind: "command", key: command.command }
                })),
                ...Object.entries(activeContribution.properties).map(([key, property]): SettingsSearchEntry => ({
                    ...base,
                    title: property.title,
                    ...(property.group ? { groupTitle: property.group.title } : {}),
                    titleResourceScope: activeScope,
                    target: { kind: "field", key }
                })),
                ...activeContribution.actions.filter(item => !item.property).map((item): SettingsSearchEntry => ({
                    ...base,
                    title: item.action.title,
                    ...(item.action.group ? { groupTitle: item.action.group.title } : {}),
                    titleResourceScope: activeScope,
                    target: { kind: "action", key: item.action.id }
                })),
                {
                    pageId: "about",
                    target: { kind: "page" },
                    title: { message: "settings-about" },
                    pageTitle: { message: "settings-about" }
                }
            ];
            return entries.filter(entry =>
            {
                let title: string;
                if (typeof entry.title === "string")
                {
                    title = entry.title;
                }
                else
                {
                    const owner = entry.titleResourceScope ? resources : host;
                    title = (["en", "zh-Hans"] as const).map(locale => owner.format(locale, entry.title, "macos", 128))
                        .join(" ");
                }
                let groupText = "";
                const groupTitle = entry.groupTitle;
                if (groupTitle)
                {
                    if (typeof groupTitle === "string")
                    {
                        groupText = groupTitle;
                    }
                    else
                    {
                        const owner =
                            entry.target.kind !== "command" && (entry.pageResourceScope ?? entry.titleResourceScope)
                                ? resources
                                : host;
                        groupText = (["en", "zh-Hans"] as const)
                            .map(locale => owner.format(locale, groupTitle, "macos", 128))
                            .join(" ");
                    }
                }
                const prefix = variant === "chat" ? "Chat 对话" : "Clipboard History 剪贴板历史";
                const commandKey = entry.target.kind === "command" ? ` ${entry.target.key}` : "";
                const text = entry.pageId === "about" ? title : `${prefix} ${groupText} ${title}${commandKey}`;
                return text.toLowerCase().includes(query.toLowerCase());
            });
        },
        windowAction: async action =>
        {
            if (variant === "host-errors")
            {
                _hostCall("window");
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "windowCloseFailed",
                    detail: "Original close <diagnostic>"
                });
            }
            if (action.kind === "toggleMaximize")
            {
                settings.maximized = !settings.maximized;
                windowUpdate?.(settings.maximized);
            }
        },
        saveHost: async request =>
        {
            if (variant === "preference-errors" && request.key === "launcherShortcut")
            {
                _hostCall("shortcutWrite");
                if (document.documentElement.dataset.hostShortcutWrite === "1")
                {
                    throw Object.assign(new Error("Fixture host transaction failed"), {
                        kind: "HostSettingsFailure",
                        primary: {
                            kind: "host",
                            code: "shortcutReleaseFailed",
                            detail: "Original release <diagnostic>"
                        },
                        rollback: {
                            kind: "host",
                            code: "preferencesRollbackFailed",
                            detail: "Original rollback <diagnostic>"
                        },
                        cleanup: {
                            kind: "host",
                            code: "shortcutCleanupFailed",
                            detail: "Original cleanup <diagnostic>"
                        },
                        confirmation: {
                            kind: "host",
                            code: "preferencesConfirmationFailed",
                            detail: "Original confirmation <diagnostic>"
                        }
                    });
                }
            }
            if (request.key === "language" && variant === "language-layout")
            {
                // Preserve the asynchronous native write so intermediate layout is observable.
                await new Promise(resolve =>
                {
                    setTimeout(resolve, 120);
                });
            }
            if (request.key === "launcherShortcut")
            {
                delete settings.shortcutError;
            }
            settings.general = { ...settings.general, [request.key]: request.value };
            if (request.key === "language")
            {
                settings.localization = {
                    preference: request.value,
                    locale: request.value === "zh-Hans" || (request.value === "system" && variant === "language-layout")
                        ? "zh-Hans"
                        : "en",
                    revision: settings.localization.revision + 1
                };
                localize?.(settings.sessionId, settings.localization);
            }
            return {
                values: settings.general,
                saved: settings.general,
                effective: settings.shortcutError ? null : settings.general,
                error: null
            };
        },
        recordShortcut: async enabled =>
        {
            _hostCall("recording");
            if (enabled && rejectShortcutRecording)
            {
                rejectShortcutRecording = false;
                throw Object.assign(new Error("Fixture recorder unavailable"), {
                    kind: "host",
                    code: "shortcutRecordingFailed",
                    detail: "Original recording <diagnostic>"
                });
            }
            return enabled;
        },
        listenShortcut: () => () =>
        {},
        readStartup: async () =>
        {
            if (variant === "host-errors")
            {
                _hostCall("startupRead");
            }
            if (rejectStartupRead)
            {
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "startupReadFailed",
                    detail: "Original startup read <diagnostic>"
                });
            }
            return "disabled";
        },
        setStartup: async enabled =>
        {
            if (variant === "host-errors" && _hostCall("startupWrite") === 1)
            {
                rejectStartupRead = true;
                throw Object.assign(new Error("Fixture host operation failed"), {
                    kind: "host",
                    code: "startupWriteUnconfirmed",
                    detail: "Original startup write <diagnostic>"
                });
            }
            return enabled ? "enabled" : "disabled";
        },
        setEnabled: async (_id, enabled) =>
        {
            document.documentElement.dataset.lifecycleChanges = String(
                Number(document.documentElement.dataset.lifecycleChanges ?? 0) + 1
            );
            if (rejectLifecycleChange)
            {
                rejectLifecycleChange = false;
                await new Promise<void>(resolve =>
                {
                    finishLifecycleChange = resolve;
                });
                throw Object.assign(new Error("Fixture lifecycle change failed"), {
                    error: {
                        kind: "host",
                        code: "extensionRegistrySaveFailed",
                        detail: "EACCES: /Example/config.json"
                    }
                });
            }
            const extension = clipboard;
            extension.enabled = enabled;
            extension.state = enabled ? "ready" : "disabled";
            extension.lifecycleError = null;
            await lifecycle?.(++revision, [{ ...extension }]);
        },
        invokeAction: async request =>
        {
            if (request.actionId.endsWith(".test-proxy"))
            {
                const chatValues = chat.configuration?.saved ?? {};
                const configured = _resolveChatProxy(request.actionId, chatValues);
                if (!configured)
                {
                    throw Object.assign(new Error("No proxy configured"), {
                        kind: "extension",
                        error: {
                            code: "proxy_not_configured",
                            messages: {
                                en: "Enter a proxy address to test it.",
                                "zh-Hans": "请先填写要测试的代理地址。"
                            }
                        }
                    });
                }
                if (failProxyTest)
                {
                    failProxyTest = false;
                    throw Object.assign(new Error("Proxy unreachable"), {
                        kind: "extension",
                        error: {
                            code: "proxy_unreachable",
                            messages: {
                                en: "Could not connect to the proxy. Check the address and make sure the proxy is running.",
                                "zh-Hans": "无法连接到代理，请检查地址并确认代理正在运行。"
                            },
                            detail: "127.0.0.1:8888: Connection refused"
                        }
                    });
                }
                return;
            }
            if (variant === "invocation-error")
            {
                await failFirstInvocation("error-clear-history");
            }
            document.documentElement.dataset.confirmed = "true";
        },
        save: async request =>
        {
            document.documentElement.dataset.settingsWrites = String(
                Number(document.documentElement.dataset.settingsWrites ?? 0) + 1
            );
            const failure = nextSettingsFailure;
            const heldWrite = pendingSettingsWrite && !pendingSettingsWrite.claimed ? pendingSettingsWrite : null;
            nextSettingsFailure = null;
            if (heldWrite)
            {
                heldWrite.claimed = true;
            }
            if (failure && heldWrite)
            {
                await heldWrite.promise;
                if (pendingSettingsWrite === heldWrite)
                {
                    pendingSettingsWrite = null;
                }
            }
            if (failure?.code === "rejected")
            {
                throw Object.assign(new Error("Fixture configuration admission rejected."), failure);
            }
            if (failure)
            {
                return {
                    requestId: ++revision,
                    extensionId: request.extensionId,
                    key: request.key,
                    result: { status: "failed", error: failure }
                };
            }
            const current = [application.configuration, chat.configuration, currentConfiguration]
                .find(candidate => candidate?.extensionId === request.extensionId);
            if (!current)
            {
                throw new Error("Missing configuration fixture");
            }
            const values = { ...current.values, [request.key]: request.value };
            Object.assign(current, { revision: ++revision, values, saved: values, effective: values });
            return {
                requestId: revision,
                extensionId: request.extensionId,
                key: request.key,
                result: { status: "completed", revision, values, saved: values, effective: values, error: null }
            };
        },
        saveCommandPreference: async request =>
        {
            const target = settings.extensions
                .flatMap(extension =>
                {
                    return extension.id === request.extensionId ? extension.commands : [];
                })
                .find(command => command.command === request.command);
            if (!target)
            {
                throw new Error(`Unknown fixture command: ${request.command}`);
            }
            const next = {
                ...target,
                enabled: request.enabled ?? target.enabled,
                requireConfirmation: target.confirmable
                    ? (request.requireConfirmation ?? target.requireConfirmation)
                    : false
            };
            Object.assign(target, next);
            return structuredClone(next);
        },
        pickDirectory: async () =>
        {
            _hostCall("directoryPick");
            if (rejectDirectoryPick)
            {
                rejectDirectoryPick = false;
                throw Object.assign(new Error("Fixture folder unavailable"), {
                    kind: "host",
                    code: "directoryUnavailable",
                    detail: "Original folder <diagnostic>"
                });
            }
            return "/Example/Added folder";
        }
    };

    return {
        bridge,
        controls: {
            navigateSettings(extensionId?: string): void
            {
                navigate?.({ revision: ++revision, extensionId: extensionId ?? null });
            },
            async changeSettingsLanguage(locale: "en" | "zh-Hans"): Promise<void>
            {
                await bridge.saveHost({ key: "language", value: locale });
            },
            async publishLifecycleFailure(phase: "restarting" | "restartLimitReached"): Promise<void>
            {
                clipboard.pending = phase === "restarting";
                clipboard.state = phase === "restarting" ? "starting" : "failed";
                clipboard.lifecycleError = phase === "restarting"
                    ? { phase, failure: initializationFailure }
                    : {
                        phase,
                        original: {
                            error: { kind: "host", code: "extensionExited" },
                            diagnostic: "first process stderr"
                        },
                        failure: initializationFailure
                    };
                rejectLifecycleChange = true;
                await lifecycle?.(++revision, [structuredClone(clipboard)]);
            },
            finishLifecycleFailure(): void
            {
                finishLifecycleChange?.();
                finishLifecycleChange = undefined;
            },
            async finishSettingsProgress(
                error: "applicationFailure" | ConfigurationSaveError | null = null
            ): Promise<void>
            {
                let failure = error === "applicationFailure" ? null : error;
                if (error === "applicationFailure")
                {
                    const resourceSet = new ResourceSet(applicationResources);
                    const message = { message: "error-apply-configuration" };
                    failure = {
                        code: "savedButNotApplied",
                        cause: {
                            kind: "extension",
                            error: {
                                error: {
                                    code: "configuration_apply_failed",
                                    message,
                                    detail: "device permission denied <original>"
                                },
                                messages: {
                                    en: resourceSet.format("en", message, "macos", 2048, false),
                                    "zh-Hans": resourceSet.format("zh-Hans", message, "macos", 2048, false)
                                }
                            }
                        }
                    };
                }
                const update = application.application;
                const current = application.configuration;
                if (!update || !current)
                {
                    throw new Error("Missing application progress fixture");
                }
                await applicationUpdate?.({
                    ...update,
                    result: {
                        status: "completed",
                        revision: 2,
                        values: current.values,
                        saved: current.saved,
                        effective: failure ? null : current.values,
                        error: failure
                    }
                });
                document.documentElement.dataset.progressCompleted = "true";
            },
            async publishForeignProgress(): Promise<void>
            {
                const update = application.application;
                if (!update)
                {
                    throw new Error("Missing application progress fixture");
                }
                await applicationUpdate?.({
                    ...update,
                    resourceScope: clipboardScope,
                    result: {
                        status: "running",
                        progress: { label: { message: "progress-scanning-sources" }, completed: 2, total: 3 }
                    }
                });
            },
            failNextSettingsWrite(code: "rejected" | "unconfirmed", hold = false): void
            {
                if (hold)
                {
                    let release!: () => void;
                    const promise = new Promise<void>(resolve =>
                    {
                        release = resolve;
                    });
                    pendingSettingsWrite = { promise, release, claimed: false };
                }
                else
                {
                    pendingSettingsWrite = null;
                }
                nextSettingsFailure = {
                    code,
                    cause: {
                        kind: "host",
                        code: code === "rejected" ? "invalidConfiguration" : "configurationUnconfirmed",
                        detail: "fixture original diagnostic <retained>"
                    }
                };
            },
            failNextProxyTest(fail: boolean): void
            {
                failProxyTest = fail;
            },
            releaseSettingsWrite(): void
            {
                const gate = pendingSettingsWrite;
                pendingSettingsWrite = null;
                gate?.release();
            },
            setStartupReadFailure(reject: boolean): void
            {
                rejectStartupRead = reject;
            }
        }
    };
}

const defaultFixture = createSettingsFixtureBridge();

export const settingsBridge = defaultFixture.bridge;
export const {
    navigateSettings,
    changeSettingsLanguage,
    publishLifecycleFailure,
    finishLifecycleFailure,
    finishSettingsProgress,
    publishForeignProgress,
    failNextSettingsWrite,
    failNextProxyTest,
    releaseSettingsWrite,
    setStartupReadFailure
} = defaultFixture.controls;

function _hostCall(operation: string): number
{
    const key = `host${operation[0]?.toUpperCase()}${operation.slice(1)}`;
    const count = Number(document.documentElement.dataset[key] ?? 0) + 1;
    document.documentElement.dataset[key] = String(count);
    return count;
}

function _resolveChatProxy(actionId: string, values: Record<string, unknown>): unknown
{
    const overrides: Record<string, string> = {
        "chat.codex.test-proxy": "chat.codex.proxy",
        "chat.claude.test-proxy": "chat.claude.proxy",
        "chat.antigravity.test-proxy": "chat.antigravity.proxy"
    };
    const key = overrides[actionId];
    return key ? values[key] : values["chat.proxy"];
}
