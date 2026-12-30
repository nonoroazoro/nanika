import { historyPrefix } from "./catalog";
import { operationFailure } from "../../../src/localization/operation-errors";
import { ResourceSet } from "../../../src/localization/ResourceSet";
import { chat } from "../chat";
import { conversation } from "../conversation";
import { failFirstInvocation } from "../invocation";
import { chatScope, clipboardResources, clipboardScope } from "../localization";
import { providerDetail } from "../providers";
import { clipboard, configuration } from "../settings";

import type { LauncherFixtureControls } from "./LauncherFixtureControls";
import type { LauncherFixtureState } from "./LauncherFixtureState";
import type { NanikaBridge } from "../../../src/bridge/NanikaBridge";
import type { Action } from "../../../src/generated/Action";
import type { ConfigurationSaveError } from "../../../src/generated/ConfigurationSaveError";
import type { OperationError } from "../../../src/generated/OperationError";
import type { ViewEventReceipt } from "../../../src/generated/ViewEventReceipt";
import type { ViewInteractionRequest } from "../../../src/types/ViewInteractionRequest";

const clearEntry = configuration.actions[0]?.action;
if (!clearEntry)
{
    throw new Error("Clear action fixture is missing");
}
const clearAction: Action = clearEntry;
const snippet = "const message = 'Hello, Nanika';\n";

type ListFixtureControls = Pick<
    LauncherFixtureControls,
    "allowTextRead" | "completeViewFailure" | "failNextConfigurationSave"
>;

/**
 * Create list/detail navigation, context/configuration menu, and error-simulation handlers.
 * @param state Shared launcher fixture session state
 */
export function createListFixture(state: LauncherFixtureState): {
    controls: ListFixtureControls;
    handleErrorSimulation(request: ViewInteractionRequest): Promise<void>;
    handleListEvent(request: ViewInteractionRequest): Promise<ViewEventReceipt | null>;
    invokeCandidate: NanikaBridge["invokeCandidate"];
    invokeConfigurationMenu: NanikaBridge["invokeConfigurationMenu"];
    invokeContextMenu: NanikaBridge["invokeContextMenu"];
    readConfigurationMenu: NanikaBridge["readConfigurationMenu"];
    readContextMenu: NanikaBridge["readContextMenu"];
    readText: NanikaBridge["readText"];
}
{
    let syntaxHighlighting = true;
    let configurationFailure: ConfigurationSaveError | undefined;
    let textReadAvailable = false;
    let viewUpdateFailed = false;
    let viewCloseFailed = false;
    let finishViewFailure: (() => void) | undefined;

    return {
        invokeCandidate: async request =>
        {
            if (state.variant === "shortcuts" && request.entryId === "3")
            {
                document.documentElement.dataset.shortcutInvocations = String(
                    Number(document.documentElement.dataset.shortcutInvocations ?? 0) + 1
                );
                document.documentElement.dataset.shortcutRequest = JSON.stringify(request);
                while (document.documentElement.dataset.shortcutPaused === "true")
                {
                    await new Promise(resolve =>
                    {
                        requestAnimationFrame(resolve);
                    });
                }
                if (document.documentElement.dataset.shortcutFailure === "true")
                {
                    throw Object.assign(new Error("Fixture action failed"), {
                        kind: "host",
                        code: "actionUnavailable"
                    });
                }
                return state.snapshot.navigation.revision;
            }
            if (state.variant === "invocation-error" || state.variant === "host-service-error")
            {
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    error: null,
                    revision: state.snapshot.navigation.revision + 1
                };
                state.publish();
                try
                {
                    await failFirstInvocation(
                        state.variant === "host-service-error" ? "error-host-service" : "error-open-history"
                    );
                }
                catch (error)
                {
                    state.snapshot.navigation = {
                        ...state.snapshot.navigation,
                        error: operationFailure(error, "invocationFailed"),
                        revision: state.snapshot.navigation.revision + 1
                    };
                    state.publish();
                    throw error;
                }
            }
            if (request.entryId !== "0")
            {
                const dialog = document.querySelector("[role=alertdialog]");
                document.documentElement.dataset.confirmationAtInvoke = JSON.stringify({
                    confirmed: request.invocation === "confirmed",
                    disableConfirmation: Boolean(request.disableConfirmation),
                    opacity: dialog ? Number(getComputedStyle(dialog).opacity) : 0
                });
                document.documentElement.dataset.invocationCount = String(
                    Number(document.documentElement.dataset.invocationCount ?? 0) + 1
                );
                document.documentElement.dataset.confirmed = "true";
                document.documentElement.dataset.dismissed = "true";
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1
                };
                state.publish();
                return state.snapshot.navigation.revision;
            }
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                revision: state.snapshot.navigation.revision + 1,
                routeIds: [1],
                current: {
                    routeId: 1,
                    extensionId: state.variant?.startsWith("chat-") || state.variant?.startsWith("conversation")
                        ? chat.id
                        : "nanika.clipboard",
                    extensionName: { message: "extension-name" },
                    resourceScope: state.variant?.startsWith("chat-") || state.variant?.startsWith("conversation")
                        ? chatScope
                        : clipboardScope,
                    extensionIconUrl: state.variant?.startsWith("chat-") || state.variant?.startsWith("conversation")
                        ? chat.iconUrl
                        : clipboard.iconUrl,
                    instanceId: 1,
                    generation: 1,
                    viewId: "clipboard.history",
                    revision: 1,
                    view: state.localizedViews[state.variant ?? ""] ?? {
                        kind: "detail",
                        detail: {
                            title: "Code preview",
                            content: {
                                kind: "text",
                                value: snippet,
                                syntax_highlighting: true,
                                document: {
                                    id: "snippet",
                                    revision: "1",
                                    utf16Length: snippet.length,
                                    lineCount: 2,
                                    maxLineLength: snippet.trimEnd().length,
                                    totalChunks: 1
                                }
                            },
                            metadata: [],
                            actions: []
                        }
                    }
                }
            };
            if (state.variant?.startsWith("conversation"))
            {
                state.snapshot.navigation.conversationInput = {
                    routeId: 1,
                    binding: conversation.binding,
                    nextSubmission: 1,
                    consumedPermissions: []
                };
            }
            state.publish();
            return state.snapshot.navigation.revision;
        },
        handleErrorSimulation: async request =>
        {
            const failUpdate = state.variant === "view-error" && !viewUpdateFailed
                && request.operation.kind === "event" && request.operation.event.kind === "filterChanged";
            const failClose = state.variant === "view-error" && !viewCloseFailed && request.operation.kind === "back";
            if (!failUpdate && !failClose)
            {
                return;
            }
            viewUpdateFailed = viewUpdateFailed || failUpdate;
            viewCloseFailed = viewCloseFailed || failClose;
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                error: null,
                revision: state.snapshot.navigation.revision + 1
            };
            state.publish();
            await new Promise<void>(resolve =>
            {
                finishViewFailure = resolve;
            });
            const message = { message: failClose ? "error-close-history" : "error-update-history" };
            const errorResources = new ResourceSet(clipboardResources);
            const failure: OperationError = {
                kind: "extension",
                error: {
                    error: {
                        code: failClose ? "view_close_failed" : "view_update_failed",
                        message,
                        detail: `EACCES: /Example/历史.db${
                            failClose ? "\nBounded original diagnostic".repeat(300) : ""
                        }`
                    },
                    messages: {
                        en: errorResources.format("en", message, "macos", 2048, false),
                        "zh-Hans": errorResources.format("zh-Hans", message, "macos", 2048, false)
                    }
                }
            };
            const error: OperationError = failClose
                ? { kind: "cleanup", primary: { kind: "host", code: "navigationDepthReached" }, cleanup: failure }
                : failure;
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                error,
                revision: state.snapshot.navigation.revision + 1
            };
            state.publish();
            throw Object.assign(new Error("Fixture view operation failed"), error);
        },
        handleListEvent: async request =>
        {
            const current = state.snapshot.navigation.current;
            if (current?.view.kind !== "list" || request.operation.kind !== "event")
            {
                return null;
            }
            const event = request.operation.event;
            if (
                state.variant === "conversation-refinements" && current.viewId === "conversation.history"
                && event.kind === "listRangeChanged"
                && current.view.list.has_more && !current.view.list.empty_loading
            )
            {
                const pendingQuery = current.view.list.search_text;
                const total = current.view.list.sections[0]?.total ?? 0;
                const next = total < 50 ? 50 : 100;
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: { kind: "list", list: { ...current.view.list, empty_loading: "Loading conversations" } }
                    }
                };
                state.publish();
                setTimeout(() =>
                {
                    const active = state.snapshot.navigation.current;
                    if (
                        active?.routeId !== current.routeId || active.view.kind !== "list"
                        || active.view.list.search_text !== pendingQuery
                    )
                    {
                        return;
                    }
                    state.snapshot.navigation = {
                        ...state.snapshot.navigation,
                        revision: state.snapshot.navigation.revision + 1,
                        current: { ...active, revision: active.revision + 1, view: historyPrefix(next) }
                    };
                    document.documentElement.dataset.historyTotal = String(next);
                    state.publish();
                }, 600);
                return { viewRevision: current.revision + 1, navigationRevision: state.snapshot.navigation.revision };
            }
            if (
                current.viewId === "providers" && state.coveredConversation && event.kind === "actionInvoked"
                && event.action_id === "chat"
            )
            {
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1,
                    routeIds: [state.coveredConversation.routeId],
                    current: state.coveredConversation,
                    conversationInput: state.coveredConversationInput
                };
                state.coveredConversation = null;
                state.coveredConversationInput = undefined;
                state.publish();
                return { viewRevision: current.revision, navigationRevision: state.snapshot.navigation.revision };
            }
            const list = { ...current.view.list };
            if (event.kind === "searchChanged")
            {
                list.search_text = event.text;
                if (state.variant === "conversation-refinements" && current.viewId === "conversation.history")
                {
                    list.empty_loading = "Searching conversations";
                    const query = event.text;
                    if (!query.trim())
                    {
                        const inventory = historyPrefix(100);
                        if (inventory.kind !== "list")
                        {
                            throw new Error("Expected history inventory");
                        }
                        Object.assign(list, inventory.list, { search_text: query, empty_loading: undefined });
                    }
                    setTimeout(() =>
                    {
                        const active = state.snapshot.navigation.current;
                        if (
                            active?.routeId !== current.routeId || active.view.kind !== "list"
                            || active.view.list.search_text !== query
                        )
                        {
                            return;
                        }
                        const result = query === "missing" || query === ""
                            ? historyPrefix(query ? 0 : 100)
                            : active.view;
                        if (result.kind !== "list")
                        {
                            throw new Error("Expected history list");
                        }
                        state.snapshot.navigation = {
                            ...state.snapshot.navigation,
                            revision: state.snapshot.navigation.revision + 1,
                            current: {
                                ...active,
                                revision: active.revision + 1,
                                view: {
                                    kind: "list",
                                    list: {
                                        ...result.list,
                                        has_more: false,
                                        search_text: query,
                                        empty_loading: undefined
                                    }
                                }
                            }
                        };
                        state.publish();
                    }, query === "fast" ? 30 : 900);
                }
            }
            if (event.kind === "filterChanged" && list.filter)
            {
                list.filter = { ...list.filter, selected_value: event.value };
            }
            if (event.kind === "selectionChanged")
            {
                const item = list.sections.flatMap(section => section.items)[event.index];
                if (item)
                {
                    list.selection = { index: event.index, item };
                    if (state.variant === "chat-providers" || current.viewId === "providers")
                    {
                        list.detail = providerDetail(item);
                    }
                }
            }
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                revision: state.snapshot.navigation.revision + 1,
                current: { ...current, revision: current.revision + 1, view: { kind: "list", list } }
            };
            state.publish();
            return {
                viewRevision: state.snapshot.navigation.current?.revision ?? 1,
                navigationRevision: state.snapshot.navigation.revision
            };
        },
        readText: async request =>
        {
            if (state.variant === "text-read-error")
            {
                document.documentElement.dataset.textReads = String(
                    Number(document.documentElement.dataset.textReads ?? 0) + 1
                );
                if (textReadAvailable)
                {
                    return { ...request.read, value: "B" };
                }
                const errorResources = new ResourceSet(clipboardResources);
                throw Object.assign(new Error("Text fixture rejected the read"), {
                    kind: "extension",
                    error: {
                        error: {
                            code: "text_read_failed",
                            message: { message: "error-text-read" },
                            detail: "EACCES: /Example/私密文件.txt"
                        },
                        messages: {
                            en: errorResources.format("en", { message: "error-text-read" }, "macos", 2048),
                            "zh-Hans": errorResources.format("zh-Hans", { message: "error-text-read" }, "macos", 2048)
                        }
                    }
                });
            }
            throw new Error("Fixture has only one source chunk");
        },
        readContextMenu: async request =>
        {
            const target = request.target;
            if (state.variant !== "shortcuts" || target.kind !== "search")
            {
                return [];
            }
            const actions = state.results.find(result => result.entryId === target.entryId)?.actions;
            return actions ? actions.filter(action => action.id !== "open") : [];
        },
        invokeContextMenu: async () => null,
        readConfigurationMenu: async () => ({
            revision: 1,
            groups: [
                {
                    id: "appearance",
                    title: { message: "group-appearance" },
                    items: [{
                        kind: "toggle",
                        title: { message: "setting-clipboard-syntax-highlighting-title" },
                        key: "clipboard.syntaxHighlighting",
                        checked: syntaxHighlighting
                    }]
                },
                {
                    id: "danger-zone",
                    title: { message: "group-danger-zone" },
                    items: [{ kind: "action", action: clearAction }]
                }
            ]
        }),
        invokeConfigurationMenu: async (_request, operation) =>
        {
            if (operation.kind === "pickDirectory")
            {
                document.documentElement.dataset.directoryPickerKey = operation.key;
                // Cancellation publishes no configuration or replacement view.
                return;
            }
            if (operation.kind === "set")
            {
                const failure = configurationFailure;
                configurationFailure = undefined;
                if (failure)
                {
                    throw Object.assign(new Error("Configuration fixture rejected the change"), failure);
                }
                syntaxHighlighting = operation.value;
            }
            else if (operation.confirmed)
            {
                document.documentElement.dataset.confirmed = "true";
                document.documentElement.dataset.dismissed = "true";
            }
        },
        controls: {
            allowTextRead(): void
            {
                textReadAvailable = true;
            },
            failNextConfigurationSave(): void
            {
                configurationFailure = { code: "saveFailed", detail: "fixture disk is read-only" };
            },
            completeViewFailure(): void
            {
                finishViewFailure?.();
                finishViewFailure = undefined;
            }
        }
    };
}
