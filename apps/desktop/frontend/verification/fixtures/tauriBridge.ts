import { chat } from "./chat";
import { conversation, conversationText, historyPrompts, setupConversation } from "./conversation";
import { richConversation, richText } from "./conversation-rich";
import { failFirstInvocation } from "./invocation";
import {
    applicationResources,
    applicationScope,
    chatScope,
    clipboardResources,
    clipboardScope,
    readFixtureResources,
    systemResources,
    systemScope
} from "./localization";
import { loadingProviders, noProviders, providerDetail, providers } from "./providers";
import { clipboard, configuration } from "./settings";
import { navigateSettings } from "./settingsBridge";
import { localizedFiles, localizedList, longLabels, textReadFailure } from "./view";
import applicationIcon from "../../../../extensions/built-in/application/assets/icon.png?url";
import { DETAIL_TEXT_BATCH_CHARS } from "../../src/generated/limits";
import { operationFailure } from "../../src/localization/operation-errors";
import { ResourceSet } from "../../src/localization/ResourceSet";

import type { FixtureRoot, FixtureSnapshot, FixtureView } from "./ConversationFixture";
import type { NanikaBridge } from "../../src/bridge/NanikaBridge";
import type { ComposerDropEvent } from "../../src/generated/ComposerDropEvent";
import type { ConfigurationSaveError } from "../../src/generated/ConfigurationSaveError";
import type { ConversationInputSnapshot } from "../../src/generated/ConversationInputSnapshot";
import type { ConversationPromptPart } from "../../src/generated/ConversationPromptPart";
import type { OperationError } from "../../src/generated/OperationError";
import type { SearchResult } from "../../src/generated/SearchResult";

type FixtureFilePart = Extract<ConversationPromptPart, { kind: "file"; }>;
const _composerDropListeners = new Set<(event: ComposerDropEvent) => void>();
let _pendingComposerPick: ((files: FixtureFilePart[]) => void) | undefined;
let _rejectComposerPick: ((reason: Error) => void) | undefined;
let _deferComposerPick = false;

function _fixtureComposerFiles(paths: string[]): FixtureFilePart[]
{
    return paths.map((path, index) => ({
        kind: "file",
        id: String(index),
        name: path.split("/").at(-1) ?? path,
        path,
        size: 128,
        image: path.endsWith(".png")
    }));
}

const clearAction = configuration.actions[0]?.action;
if (!clearAction)
{
    throw new Error("Clear action fixture is missing");
}
const snippet = "const message = 'Hello, Nanika';\n";
let syntaxHighlighting = true;
let configurationFailure: ConfigurationSaveError | undefined;
const params = new URLSearchParams(location.search);
const variant = params.get("state");
const continuousChunks = new Map<string, string[]>();
const submissionTexts = new Map<string, string>();
let transcriptKeys: string[] = [];
let transcriptEpoch = 0;
let textReadAvailable = false;
let conversationReadFailed = false;
let viewUpdateFailed = false;
let viewCloseFailed = false;
let finishViewFailure: (() => void) | undefined;
const localizedViews: Record<string, FixtureView> = {
    "chat-providers": providers,
    "chat-providers-empty": noProviders,
    "chat-providers-loading": loadingProviders,
    "conversation-setup": { kind: "conversation", conversation: setupConversation },
    "conversation-loading": {
        kind: "conversation",
        conversation: {
            ...conversation,
            loading: "Restoring your conversation…",
            messages: [],
            selects: [],
            summary: [],
            metadata: [],
            permissions: [],
            actions: conversation.actions.map(action => ({ ...action, enabled: false }))
        }
    },
    conversation: { kind: "conversation", conversation },
    "conversation-providers-loading": { kind: "conversation", conversation },
    "conversation-submit": { kind: "conversation", conversation: { ...conversation, permissions: [] } },
    "conversation-rich": { kind: "conversation", conversation: richConversation },
    "conversation-refinements": { kind: "conversation", conversation },
    "localized-list": localizedList,
    "long-labels": longLabels,
    "localized-files": localizedFiles,
    "text-read-error": textReadFailure,
    "view-error": localizedList
};
const results: SearchResult[] = ([
    {
        title: "Clipboard History",
        extensionId: "com.nanika.clipboard",
        subtitle: { kind: "label", text: "Clipboard" },
        icon: { kind: "image", url: clipboard.iconUrl },
        entryType: "view"
    },
    {
        title: { message: "action-trash-empty-title" },
        extensionId: "com.nanika.system",
        subtitle: { kind: "label", text: { message: "extension-name" } },
        icon: { kind: "symbol", name: "trash" },
        entryType: "action"
    },
    {
        title: { message: "action-trash-open-title" },
        extensionId: "com.nanika.system",
        subtitle: { kind: "label", text: { message: "extension-name" } },
        icon: { kind: "symbol", name: "folder-open" },
        entryType: "action"
    },
    {
        title: variant === "isolated-title"
            ? "shortcut\u206842\u2069"
            : "A long application name for overflow and truncation verification",
        extensionId: "com.nanika.application",
        subtitle: { kind: "label", text: "Application" },
        icon: { kind: "image", url: applicationIcon },
        entryType: "action"
    }
] satisfies Array<Pick<SearchResult, "entryType" | "extensionId" | "icon" | "subtitle" | "title">>).map((
    entry,
    index
) => ({
    ...entry,
    instanceId: 1,
    resourceScope: entry.extensionId === systemScope.extensionId ? systemScope : null,
    entryId: String(index),
    actionId: "open",
    actions: [{
        id: "open",
        title: index === 1 ? { message: "action-trash-empty-title" } : entry.title,
        style: index === 1 ? "destructive" : "primary",
        enabled: true,
        allow_default_execution: index !== 1,
        group: null,
        ...(index === 1
            ? {
                confirmation_title: { message: "action-trash-empty-confirmation-title" },
                confirmation_description: { message: "action-trash-empty-confirmation-description" }
            }
            : {})
    }],
    kind: "Extension"
}));
if (variant === "shortcuts")
{
    const result = results[3];
    if (!result)
    {
        throw new Error("Shortcut result fixture is missing");
    }
    result.extensionId = "external.shortcuts";
    result.actions.push(
        {
            id: "custom.location",
            title: "Show location",
            style: "secondary",
            enabled: true,
            allow_default_execution: false,
            group: null,
            shortcut: { key: { kind: "virtual", value: "Enter" }, modifiers: ["primary"] }
        },
        {
            id: "custom.inspect",
            title: "Inspect",
            style: "secondary",
            enabled: true,
            allow_default_execution: false,
            group: null,
            shortcut: { key: { kind: "physical", value: "KeyK" }, modifiers: ["primary", "shift"] }
        },
        {
            id: "custom.disabled",
            title: "Unavailable",
            style: "secondary",
            enabled: false,
            allow_default_execution: false,
            group: null,
            shortcut: { key: { kind: "virtual", value: "9" }, modifiers: ["primary"] }
        },
        {
            id: "custom.confirm",
            title: "Confirm action",
            style: "destructive",
            enabled: true,
            allow_default_execution: false,
            confirmation_title: "Proceed with this action?",
            group: null,
            shortcut: { key: { kind: "virtual", value: "Enter" }, modifiers: ["primary", "shift"] }
        }
    );
}
if (variant === "scroll-layout")
{
    const source = results.at(-1);
    if (!source)
    {
        throw new Error("Application fixture is missing");
    }
    results.push(...Array.from({ length: 30 }, (_, index) => ({
        ...source,
        entryId: `scroll-${index}`,
        title: `Application ${index}`
    })));
}
const resources = new ResourceSet(systemResources);
const searchTitles = new Map(
    results.map(result => [
        result.entryId,
        (["en", "zh-Hans"] as const).map(locale =>
        {
            return resources.format(
                locale,
                result.title,
                params.get("platform") === "windows" ? "windows" : "macos",
                128
            ).replace(/[\u2066-\u2069]/gu, "").toLowerCase();
        })
    ])
);
let listener: Parameters<NanikaBridge["openSession"]>[0] | undefined;
let publishedResults: SearchResult[] = [];
let coveredConversation: FixtureSnapshot | null = null;
let coveredConversationInput: ConversationInputSnapshot | undefined;
let snapshot: FixtureRoot = {
    sessionId: 1,
    localization: { preference: "system", locale: "en", revision: 1 },
    requestId: 0,
    revision: 1,
    resultRevision: 1,
    resultOffset: 0,
    totalResults: results.length,
    query: "",
    phase: "ready",
    error: null,
    results,
    pendingExtensions: [],
    warnings: [],
    textInvalidations: [],
    navigation: { revision: 1, routeIds: [], current: null, busy: false, error: null }
};

export const tauriBridge: NanikaBridge = {
    readResources: async request => readFixtureResources(request.scope),
    readStartupDiagnostic: async sessionId =>
    {
        if (
            sessionId !== snapshot.sessionId
            || (variant !== "startup-failure" && variant !== "startup-diagnostic-error")
        )
        {
            throw new Error("No startup diagnostic");
        }
        document.documentElement.dataset.startupDiagnosticReads = String(
            Number(document.documentElement.dataset.startupDiagnosticReads ?? 0) + 1
        );
        if (variant === "startup-diagnostic-error" && document.documentElement.dataset.startupDiagnosticReads === "1")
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
        listener = callback;
        if (variant === "failure")
        {
            throw new Error("Fixture search unavailable");
        }
        if (variant === "startup-failure" || variant === "startup-diagnostic-error")
        {
            snapshot = {
                ...snapshot,
                results: [],
                totalResults: 0,
                phase: "error",
                error: { kind: "host", code: "hostStorageUnavailable" }
            };
        }
        if (variant === "loading" || variant === "empty")
        {
            snapshot = {
                ...snapshot,
                results: [],
                totalResults: 0,
                phase: variant === "loading" ? "searching" : "ready"
            };
        }
        _publish();
        return {
            sessionId: 1,
            localization: { preference: "system", locale: "en", revision: 1 },
            version: "0.1.0",
            platform: params.get("platform") === "windows" ? "windows" : "macos",
            maxQueryChars: 1024,
            resourceOrigin: location.origin
        };
    },
    closeSession: async () =>
    {
        listener = undefined;
    },
    publishQuery: async request =>
    {
        document.documentElement.dataset.queryCount = String(
            Number(document.documentElement.dataset.queryCount ?? 0) + 1
        );
        document.documentElement.dataset.maximumQueryLength = String(
            Math.max(Number(document.documentElement.dataset.maximumQueryLength ?? 0), Array.from(request.query).length)
        );
        if (variant === "query-error" && request.query === "app")
        {
            throw Object.assign(new Error("Fixture host operation failed"), {
                kind: "host",
                code: "searchSubmissionFailed",
                detail: "Original query <diagnostic>"
            });
        }
        const filtered = results.filter(item =>
        {
            return searchTitles.get(item.entryId)?.some(title => title.includes(request.query.toLowerCase()));
        });
        snapshot = {
            ...snapshot,
            query: request.query,
            requestId: request.requestId,
            phase: "searching",
            results: [],
            totalResults: 0
        };
        _publish();
        await new Promise(resolve =>
        {
            requestAnimationFrame(resolve);
        });
        snapshot = {
            ...snapshot,
            query: request.query,
            requestId: request.requestId,
            results: filtered,
            totalResults: filtered.length,
            phase: "ready",
            resultRevision: snapshot.resultRevision + 1
        };
        _publish();
    },
    readResults: async () =>
    {},
    invokeCandidate: async request =>
    {
        if (variant === "shortcuts" && request.entryId === "3")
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
                throw Object.assign(new Error("Fixture action failed"), { kind: "host", code: "actionUnavailable" });
            }
            return;
        }
        if (variant === "invocation-error" || variant === "host-service-error")
        {
            snapshot.navigation = {
                ...snapshot.navigation,
                busy: true,
                error: null,
                revision: snapshot.navigation.revision + 1
            };
            _publish();
            try
            {
                await failFirstInvocation(
                    variant === "host-service-error" ? "error-host-service" : "error-open-history"
                );
            }
            catch (error)
            {
                snapshot.navigation = {
                    ...snapshot.navigation,
                    busy: false,
                    error: operationFailure(error, "invocationFailed"),
                    revision: snapshot.navigation.revision + 1
                };
                _publish();
                throw error;
            }
            snapshot.navigation = { ...snapshot.navigation, busy: false };
        }
        if (request.entryId !== "0")
        {
            const dialog = document.querySelector("[role=alertdialog]");
            document.documentElement.dataset.confirmationAtInvoke = JSON.stringify({
                confirmed: request.invocation === "confirmed",
                opacity: dialog ? Number(getComputedStyle(dialog).opacity) : 0
            });
            document.documentElement.dataset.invocationCount = String(
                Number(document.documentElement.dataset.invocationCount ?? 0) + 1
            );
            document.documentElement.dataset.confirmed = "true";
            document.documentElement.dataset.dismissed = "true";
            snapshot.navigation = {
                ...snapshot.navigation,
                revision: snapshot.navigation.revision + 1
            };
            _publish();
            return;
        }
        snapshot.navigation = {
            ...snapshot.navigation,
            revision: snapshot.navigation.revision + 1,
            routeIds: [1],
            current: {
                routeId: 1,
                extensionId: variant?.startsWith("chat-") || variant?.startsWith("conversation")
                    ? chat.id
                    : "com.nanika.clipboard",
                extensionName: { message: "extension-name" },
                resourceScope: variant?.startsWith("chat-") || variant?.startsWith("conversation")
                    ? chatScope
                    : clipboardScope,
                extensionIconUrl: variant?.startsWith("chat-") || variant?.startsWith("conversation")
                    ? chat.iconUrl
                    : clipboard.iconUrl,
                instanceId: 1,
                generation: 1,
                viewId: "clipboard.history",
                revision: 1,
                view: localizedViews[variant ?? ""] ?? {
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
        if (variant?.startsWith("conversation"))
        {
            snapshot.navigation.conversationInput = {
                routeId: 1,
                binding: conversation.binding,
                nextSubmission: 1,
                consumedPermissions: []
            };
        }
        _publish();
    },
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
        const failUpdate = variant === "view-error" && !viewUpdateFailed
            && request.operation.kind === "event" && request.operation.event.kind === "filterChanged";
        const failClose = variant === "view-error" && !viewCloseFailed && request.operation.kind === "back";
        if (failUpdate || failClose)
        {
            viewUpdateFailed = viewUpdateFailed || failUpdate;
            viewCloseFailed = viewCloseFailed || failClose;
            snapshot.navigation = {
                ...snapshot.navigation,
                busy: true,
                error: null,
                revision: snapshot.navigation.revision + 1
            };
            _publish();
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
            snapshot.navigation = {
                ...snapshot.navigation,
                busy: false,
                error,
                revision: snapshot.navigation.revision + 1
            };
            _publish();
            throw Object.assign(new Error("Fixture view operation failed"), error);
        }
        snapshot.navigation = { ...snapshot.navigation, error: null };
        if (request.operation.kind === "back")
        {
            snapshot.navigation = {
                ...snapshot.navigation,
                revision: snapshot.navigation.revision + 1,
                routeIds: coveredConversation ? [coveredConversation.routeId] : [],
                current: coveredConversation
            };
            if (coveredConversation?.view.kind === "conversation")
            {
                snapshot.navigation.conversationInput = coveredConversationInput;
            }
            else
            {
                delete snapshot.navigation.conversationInput;
            }
            coveredConversation = null;
            coveredConversationInput = undefined;
            _publish();
        }
        const current = snapshot.navigation.current;
        if (
            current?.view.kind === "conversation" && request.operation.kind === "event"
            && request.operation.event.kind === "conversation"
        )
        {
            const submitted = request.operation.event.event;
            if (submitted.kind === "promptSubmitted")
            {
                Object.assign(window, { lastComposerSubmission: submitted });
            }
            const event = submitted.kind === "promptSubmitted"
                ? {
                    ...submitted,
                    kind: "textSubmitted" as const,
                    text: submitted.parts.map(part => (part.kind === "text" ? part.text : part.name)).join("")
                }
                : submitted;
            if (event.kind === "actionInvoked" && event.action_id === "new")
            {
                const view = structuredClone(current.view.conversation);
                view.binding = `new-${current.revision}`;
                view.messages = [];
                view.working = false;
                view.permissions = [];
                view.operation = null;
                snapshot.navigation = {
                    ...snapshot.navigation,
                    revision: snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: { kind: "conversation", conversation: view }
                    },
                    conversationInput: {
                        routeId: current.routeId,
                        binding: view.binding,
                        nextSubmission: 1,
                        consumedPermissions: []
                    }
                };
                _publish();
                return { viewRevision: current.revision + 1, navigationRevision: snapshot.navigation.revision };
            }
            if (event.kind === "actionInvoked" && (event.action_id === "history" || event.action_id === "providers"))
            {
                coveredConversation = current;
                coveredConversationInput = {
                    routeId: current.routeId,
                    binding: event.binding,
                    nextSubmission: event.submission_id + 1,
                    consumedPermissions: snapshot.navigation.conversationInput?.consumedPermissions ?? []
                };
                snapshot.navigation = {
                    ...snapshot.navigation,
                    revision: snapshot.navigation.revision + 1,
                    routeIds: [current.routeId, 2],
                    current: {
                        ...current,
                        routeId: 2,
                        viewId: event.action_id === "providers"
                            ? "providers"
                            : "conversation.history",
                        revision: 1,
                        view: event.action_id === "providers"
                            ? structuredClone(
                                variant === "conversation-providers-loading" ? loadingProviders : providers
                            )
                            : {
                                kind: "list",
                                list: {
                                    title: "History",
                                    has_more: false,
                                    search_placeholder: "Search history",
                                    search_text: "",
                                    empty_title: "No previous conversations",
                                    empty_description: "Return to continue your draft.",
                                    layout: "plain",
                                    sections: [],
                                    collection_id: "fixture.history",
                                    selection: null,
                                    detail: null,
                                    filter: null
                                }
                            }
                    }
                };
                if (variant === "conversation-refinements" && event.action_id === "history")
                {
                    const opened = snapshot.navigation.current;
                    if (opened)
                    {
                        opened.view = _historyPrefix(15);
                    }
                }
                delete snapshot.navigation.conversationInput;
                _publish();
                return { viewRevision: current.revision, navigationRevision: snapshot.navigation.revision };
            }
            const updated = { ...current.view.conversation };
            if (event.kind === "optionSelected")
            {
                updated.selects = updated.selects.map(select =>
                {
                    return select.id === event.control_id ? { ...select, selectedValue: event.value } : select;
                });
                updated.operation = { submissionId: event.submission_id, state: { kind: "completed" } };
                snapshot.navigation.conversationInput = {
                    routeId: current.routeId,
                    binding: updated.binding,
                    nextSubmission: event.submission_id + 1,
                    consumedPermissions: []
                };
            }
            if (variant === "conversation-submit" && event.kind === "textSubmitted" && event.control_id === "composer")
            {
                const id = `submitted-${event.submission_id}`;
                continuousChunks.set(id, [event.text]);
                historyPrompts[id] = event.text;
                updated.messages = [...updated.messages, {
                    id,
                    role: "user",
                    severity: null,
                    label: null,
                    document: {
                        id,
                        revision: "1",
                        utf16Length: event.text.length,
                        lineCount: event.text.split("\n").length,
                        maxLineLength: event.text.length,
                        totalChunks: 1
                    }
                }];
                updated.working = true;
                updated.operation = { submissionId: event.submission_id, state: { kind: "admitted" } };
                snapshot.navigation.current = {
                    ...current,
                    revision: current.revision + 1,
                    view: { kind: "conversation", conversation: updated }
                };
                snapshot.navigation.conversationInput = {
                    routeId: current.routeId,
                    binding: updated.binding,
                    nextSubmission: event.submission_id + 1,
                    consumedPermissions: []
                };
                snapshot.navigation.revision++;
                _publish();
                await new Promise(resolve =>
                {
                    setTimeout(resolve, 300);
                });
                return { viewRevision: current.revision + 1, navigationRevision: snapshot.navigation.revision };
            }
            if (event.kind === "textSubmitted" && event.control_id === "composer")
            {
                snapshot.navigation = {
                    ...snapshot.navigation,
                    revision: snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: { kind: "conversation", conversation: { ...updated, working: true } }
                    }
                };
                snapshot.textInvalidations = [{
                    extensionId: current.extensionId,
                    instanceId: current.instanceId,
                    text: { documents: null }
                }];
                _publish();
                snapshot.textInvalidations = [];
                await new Promise(resolve =>
                {
                    setTimeout(resolve, 300);
                });
            }
            if (event.kind === "actionInvoked" && event.action_id === "use-default-directory")
            {
                document.documentElement.dataset.defaultDirectoryChosen = "true";
                delete updated.setup;
                updated.actions = updated.actions.filter(action => action.id !== "use-default-directory");
                updated.disabledReason = { message: "conversation-connecting", args: { provider: "Codex" } };
            }
            if (event.kind === "textSubmitted")
            {
                updated.operation = { submissionId: event.submission_id, state: { kind: "admitted" } };
                if (event.control_id === "composer")
                {
                    let textRevision = "2";
                    if (event.text === "Long reply")
                    {
                        textRevision = "3";
                    }
                    if (event.text === "Continue long reply")
                    {
                        textRevision = "4";
                    }
                    const text = conversationText[textRevision];
                    if (text === undefined)
                    {
                        throw new Error("Missing conversation text fixture");
                    }
                    const lines = text.split("\n");
                    updated.messages = updated.messages.map(message =>
                    {
                        return message.role === "assistant"
                            ? {
                                ...message,
                                document: {
                                    ...message.document,
                                    revision: textRevision,
                                    utf16Length: text.length,
                                    lineCount: lines.length,
                                    maxLineLength: Math.max(...lines.map(line => line.length)),
                                    totalChunks: Math.ceil(text.length / DETAIL_TEXT_BATCH_CHARS)
                                }
                            }
                            : message;
                    });
                }
                if (event.control_id === "rename")
                {
                    updated.title = event.text;
                    updated.operation.state = { kind: "completed" };
                }
                snapshot.navigation.conversationInput = {
                    routeId: 1,
                    binding: updated.binding,
                    nextSubmission: event.submission_id + 1,
                    consumedPermissions: []
                };
            }
            if (event.kind === "permissionSelected")
            {
                updated.permissions = [];
            }
            snapshot.navigation = {
                ...snapshot.navigation,
                revision: snapshot.navigation.revision + 1,
                current: {
                    ...current,
                    revision: (snapshot.navigation.current?.revision ?? current.revision) + 1,
                    view: { kind: "conversation", conversation: updated }
                }
            };
            _publish();
        }
        if (
            current?.view.kind === "list"
            && request.operation.kind === "event"
        )
        {
            const event = request.operation.event;
            if (
                variant === "conversation-refinements" && current.viewId === "conversation.history"
                && event.kind === "listRangeChanged"
                && current.view.list.has_more && !current.view.list.empty_loading
            )
            {
                const pendingQuery = current.view.list.search_text;
                const total = current.view.list.sections[0]?.total ?? 0;
                const next = total < 50 ? 50 : 100;
                snapshot.navigation = {
                    ...snapshot.navigation,
                    revision: snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: { kind: "list", list: { ...current.view.list, empty_loading: "Loading conversations" } }
                    }
                };
                _publish();
                setTimeout(() =>
                {
                    const active = snapshot.navigation.current;
                    if (
                        active?.routeId !== current.routeId || active.view.kind !== "list"
                        || active.view.list.search_text !== pendingQuery
                    )
                    {
                        return;
                    }
                    snapshot.navigation = {
                        ...snapshot.navigation,
                        revision: snapshot.navigation.revision + 1,
                        current: { ...active, revision: active.revision + 1, view: _historyPrefix(next) }
                    };
                    document.documentElement.dataset.historyTotal = String(next);
                    _publish();
                }, 600);
                return { viewRevision: current.revision + 1, navigationRevision: snapshot.navigation.revision };
            }
            if (
                current.viewId === "providers" && coveredConversation && event.kind === "actionInvoked"
                && event.action_id === "chat"
            )
            {
                snapshot.navigation = {
                    ...snapshot.navigation,
                    revision: snapshot.navigation.revision + 1,
                    routeIds: [coveredConversation.routeId],
                    current: coveredConversation,
                    conversationInput: coveredConversationInput
                };
                coveredConversation = null;
                coveredConversationInput = undefined;
                _publish();
                return { viewRevision: current.revision, navigationRevision: snapshot.navigation.revision };
            }
            const list = { ...current.view.list };
            if (event.kind === "searchChanged")
            {
                list.search_text = event.text;
                if (variant === "conversation-refinements" && current.viewId === "conversation.history")
                {
                    list.empty_loading = "Searching conversations";
                    const query = event.text;
                    if (!query.trim())
                    {
                        const inventory = _historyPrefix(100);
                        if (inventory.kind !== "list")
                        {
                            throw new Error("Expected history inventory");
                        }
                        Object.assign(list, inventory.list, { search_text: query, empty_loading: undefined });
                    }
                    setTimeout(() =>
                    {
                        const active = snapshot.navigation.current;
                        if (
                            active?.routeId !== current.routeId || active.view.kind !== "list"
                            || active.view.list.search_text !== query
                        )
                        {
                            return;
                        }
                        const result = query === "missing" || query === ""
                            ? _historyPrefix(query ? 0 : 100)
                            : active.view;
                        if (result.kind !== "list")
                        {
                            throw new Error("Expected history list");
                        }
                        snapshot.navigation = {
                            ...snapshot.navigation,
                            revision: snapshot.navigation.revision + 1,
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
                        _publish();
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
                    if (variant === "chat-providers" || current.viewId === "providers")
                    {
                        list.detail = providerDetail(item);
                    }
                }
            }
            snapshot.navigation = {
                ...snapshot.navigation,
                revision: snapshot.navigation.revision + 1,
                current: { ...current, revision: current.revision + 1, view: { kind: "list", list } }
            };
            _publish();
        }
        return {
            viewRevision: snapshot.navigation.current?.revision ?? 1,
            navigationRevision: snapshot.navigation.revision
        };
    },
    dismissLauncher: async () =>
    {
        document.documentElement.dataset.dismissed = "true";
    },
    openSettings: async extensionId =>
    {
        navigateSettings(extensionId);
        location.assign(`?surface=settings${extensionId ? `&extension=${encodeURIComponent(extensionId)}` : ""}`);
    },
    readKeyboardLayout: async () => ({ KeyK: "T" }),
    readContextMenu: async request =>
    {
        const target = request.target;
        if (variant !== "shortcuts" || target.kind !== "search")
        {
            return [];
        }
        return results.find(result => result.entryId === target.entryId)?.actions.filter(action => action.id !== "open")
            ?? [];
    },
    invokeContextMenu: async () => null,
    readSource: async request =>
    {
        if (request.read.kind === "text")
        {
            return { kind: "text", chunk: await tauriBridge.readText({ ...request, read: request.read.read }) };
        }
        const read = request.read.read;
        const view = snapshot.navigation.current?.view;
        if (view?.kind !== "conversation")
        {
            throw new Error("Transcript unavailable");
        }
        if (read.kind === "text")
        {
            return { kind: "text", chunk: await tauriBridge.readText({ ...request, read: read.read }) };
        }
        const entries = await Promise.all(
            view.conversation.messages.slice(read.offset, read.offset + 64).map(async (message, index) =>
            {
                let preview = "";
                if (message.role === "user")
                {
                    // The index preview is independent of the intentionally failing body read.
                    if (message.document.id === "0")
                    {
                        preview = "Hello there!";
                    }
                    else
                    {
                        preview = (await tauriBridge.readText({
                            ...request,
                            read: { documentId: message.document.id, revision: message.document.revision, index: 0 }
                        })).value.slice(0, 256);
                    }
                }
                return { ordinal: read.offset + index, message: structuredClone(message), preview };
            })
        );
        const next = read.offset + entries.length;
        return {
            kind: "transcript",
            source: read.source,
            offset: read.offset,
            entries,
            next: next < view.conversation.messages.length ? next : null
        };
    },
    readText: async request =>
    {
        if (request.read.documentId === "submission-answer")
        {
            const value = submissionTexts.get(request.read.revision);
            if (value === undefined)
            {
                throw new Error("Unknown submission revision");
            }
            return { ...request.read, value };
        }
        if (variant === "conversation-rich")
        {
            const text = richText[request.read.documentId];
            if (text === undefined)
            {
                throw new Error("Unknown rich document");
            }
            return { ...request.read, value: text };
        }
        if (variant === "conversation" && request.read.documentId === "0" && !conversationReadFailed)
        {
            conversationReadFailed = true;
            throw new Error("Message read unavailable");
        }
        if (variant === "conversation" || variant === "conversation-loading" || variant === "conversation-submit")
        {
            if (request.read.revision !== "1")
            {
                await new Promise(resolve =>
                {
                    setTimeout(resolve, 180);
                });
            }
            const chunks = continuousChunks.get(request.read.documentId);
            if (chunks)
            {
                const value = chunks[request.read.index];
                if (value === undefined)
                {
                    throw new Error("Unknown text chunk");
                }
                return { ...request.read, value };
            }
            let text = historyPrompts[request.read.documentId] ?? conversationText[request.read.revision];
            if (request.read.documentId === "0")
            {
                text = "Hello there!";
            }
            else if (request.read.documentId === "cli-error")
            {
                text = "401 Unauthorized: CLI request failed";
            }
            else if (request.read.documentId === "writer-error")
            {
                text = "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer";
            }
            else if (request.read.documentId === "feedback")
            {
                text = request.read.revision === "0" ? "" : "Reply started.";
            }
            if (text === undefined)
            {
                throw new Error("Missing conversation text revision");
            }
            const start = request.read.index * DETAIL_TEXT_BATCH_CHARS;
            return { ...request.read, value: text.slice(start, start + DETAIL_TEXT_BATCH_CHARS) };
        }
        if (variant === "text-read-error")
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
    pickComposerFiles: async () =>
    {
        if (_deferComposerPick)
        {
            _deferComposerPick = false;
            return new Promise((resolve, reject) =>
            {
                _pendingComposerPick = resolve;
                _rejectComposerPick = reject;
            });
        }
        return _fixtureComposerFiles(["/tmp/screenshot.png", "/tmp/notes.txt"]);
    },
    subscribeComposerDrops: dropListener =>
    {
        _composerDropListeners.add(dropListener);
        return () =>
        {
            _composerDropListeners.delete(dropListener);
        };
    }
};

export function allowTextRead(): void
{
    textReadAvailable = true;
}

export function failNextConfigurationSave(): void
{
    configurationFailure = { code: "saveFailed", detail: "fixture disk is read-only" };
}

export function changeLauncherLanguage(locale: "en" | "zh-Hans"): void
{
    snapshot.localization = { preference: locale, locale, revision: snapshot.localization.revision + 1 };
    _publish(false);
}

export function setCatalogWarning(enabled: boolean): void
{
    const applicationBundle = new ResourceSet(applicationResources);
    const message = { message: "error-refresh-catalog" };
    snapshot.warnings = enabled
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
                            detail: Array.from({ length: 200 }, (_, index) => `EACCES: /Example/应用/${index}`).join(
                                "\n"
                            )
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
    _publish(false);
}

function _publish(includeResults = true): void
{
    snapshot.revision++;
    const current = snapshot.navigation.current;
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
            revision: snapshot.revision,
            count: current.view.conversation.messages.length
        };
    }
    const next = structuredClone(snapshot);
    // The real bridge retains the previous array when the host omits an unchanged result window.
    publishedResults = includeResults ? next.results : publishedResults;
    next.results = publishedResults;
    void listener?.(next);
}

export function completeViewFailure(): void
{
    finishViewFailure?.();
    finishViewFailure = undefined;
}

/**
 * Complete the native-restore fixture without replacing its route or draft authority.
 */
export function completeConversationRestore(working = false): void
{
    const current = snapshot.navigation.current;
    if (variant !== "conversation-loading" || current?.view.kind !== "conversation")
    {
        throw new Error("Expected the restoring conversation fixture");
    }
    snapshot.navigation = {
        ...snapshot.navigation,
        revision: snapshot.navigation.revision + 1,
        current: {
            ...current,
            revision: current.revision + 1,
            view: { kind: "conversation", conversation: { ...conversation, working, permissions: [] } }
        }
    };
    _publish();
}

/**
 * Publish an empty working reply, then its first text on the same message identity.
 * @param ready Whether the first response text has arrived
 */
export function publishConversationFeedback(ready: boolean): void
{
    const current = snapshot.navigation.current;
    if (variant !== "conversation-loading" || current?.view.kind !== "conversation")
    {
        throw new Error("Expected the conversation feedback fixture");
    }
    const messages = Object.entries({ ...historyPrompts, feedback: ready ? "Reply started." : "" }).map((
        [id, text]
    ) => ({
        id,
        role: id === "feedback" ? "assistant" as const : "user" as const,
        severity: null,
        label: null,
        document: {
            id,
            revision: id === "feedback" && !ready ? "0" : "1",
            utf16Length: text.length,
            lineCount: 1,
            maxLineLength: text.length,
            totalChunks: Math.max(1, Math.ceil(text.length / DETAIL_TEXT_BATCH_CHARS))
        }
    }));
    snapshot.navigation = {
        ...snapshot.navigation,
        revision: snapshot.navigation.revision + 1,
        current: {
            ...current,
            revision: current.revision + 1,
            view: {
                kind: "conversation",
                conversation: { ...conversation, messages, working: true, permissions: [] }
            }
        }
    };
    _publish();
}

/**
 * Publish localized failure and interruption states without altering the draft owner.
 * @param status State presented through the ordinary conversation publication
 */
export function publishConversationStatus(status: "failed" | "interrupted" | "setup" | "signin" | "writer"): void
{
    completeConversationRestore();
    const current = snapshot.navigation.current;
    if (current?.view.kind !== "conversation")
    {
        throw new Error("Expected a conversation status fixture");
    }
    const view = current.view.conversation;
    view.disabledReason = null;
    view.actions = view.actions.map(action => ({ ...action, enabled: true }));
    view.operation = null;
    if (status === "failed" || status === "signin" || status === "writer")
    {
        view.messages = [...view.messages, {
            id: "cli-error",
            details: { timestamp: 1_700_000_000, activity: false, durationMs: null, attachments: [] },
            explanation: status === "writer" ? { message: "conversation-thread-in-use" } : undefined,
            role: "system",
            severity: "error",
            label: { message: status !== "signin" ? "conversation-error" : "context-codex-sign-in-required" },
            document: {
                id: status === "writer" ? "writer-error" : "cli-error",
                revision: "1",
                utf16Length: (status === "writer"
                    ? "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer"
                    : "401 Unauthorized: CLI request failed").length,
                lineCount: 1,
                maxLineLength: "401 Unauthorized: CLI request failed".length,
                totalChunks: 1
            }
        }];
    }
    if (status === "setup")
    {
        view.setup = setupConversation.setup;
        view.rename = null;
        view.actions = setupConversation.actions;
        view.disabledReason = null;
        view.actions = view.actions.map(action => ({ ...action, enabled: true }));
    }
    if (status === "interrupted")
    {
        view.messages = view.messages.map(message =>
        {
            return message.role === "assistant"
                ? { ...message, role: "tool", label: { message: "tool-interrupted" } }
                : message;
        });
    }
    _publish();
}

function _historyPrefix(total: number): FixtureView
{
    const items = Array.from({ length: total }, (_, index) => ({
        id: `history-${index}`,
        title: `History row ${index}`,
        subtitle: null,
        icon: null,
        actions: [{
            id: "resume",
            title: "Resume",
            style: "primary" as const,
            enabled: true,
            allow_default_execution: true,
            group: null
        }]
    }));
    return {
        kind: "list",
        list: {
            title: "History",
            has_more: total < 100,
            search_placeholder: "Search history",
            search_text: "",
            empty_title: "No history",
            empty_description: "",
            layout: "plain",
            collection_id: "lazy-history",
            sections: [{ id: "history", title: null, offset: 0, total, items }],
            selection: items[0] ? { index: 0, item: items[0] } : null,
            detail: null,
            filter: null
        }
    };
}

/** Publish one continuous transcript without changing source identities or order. */
export function publishContinuousTranscript(
    items: Array<{
        details?: typeof conversation.messages[number]["details"];
        id: string;
        role: "assistant" | "system" | "tool" | "user";
        text: string;
    }>
): void
{
    const current = snapshot.navigation.current;
    if (current?.view.kind !== "conversation")
    {
        throw new Error("Expected a conversation");
    }
    current.view.conversation.messages = items.map(item =>
    {
        const chars = Array.from(item.text);
        const chunks: string[] = [];
        for (let offset = 0; offset < chars.length || offset === 0; offset += DETAIL_TEXT_BATCH_CHARS)
        {
            chunks.push(chars.slice(offset, offset + DETAIL_TEXT_BATCH_CHARS).join(""));
        }
        continuousChunks.set(item.id, chunks);
        historyPrompts[item.id] = item.text;
        return {
            id: item.id,
            role: item.role,
            details: item.details,
            severity: null,
            label: null,
            document: {
                id: item.id,
                revision: "1",
                utf16Length: item.text.length,
                lineCount: item.text.split("\n").length,
                maxLineLength: item.text.length,
                totalChunks: chunks.length
            }
        };
    });
    current.view.conversation.loading = undefined;
    current.revision++;
    snapshot.navigation.revision++;
    _publish();
}

/**
 * Publish native activity after the answer placeholder to exercise arrival-order independence.
 * @param phase Before tokens, streaming, or native completion
 */
export function publishActivityPhase(phase: 0 | 1 | 2 | 3): void
{
    const current = snapshot.navigation.current;
    if (current?.view.kind !== "conversation")
    {
        throw new Error("Expected conversation");
    }
    const view = structuredClone(richConversation);
    const [user, tool, search, answer] = view.messages;
    if (!user || !tool || !search || !answer)
    {
        throw new Error("Missing activity fixture");
    }
    for (const item of [user, tool, search, answer])
    {
        item.id = `running-${item.id}`;
        if (item.details)
        {
            item.details.turnId = "rich-turn";
            if (phase !== 2)
            {
                delete item.details.turnDurationMs;
            }
        }
    }
    if (phase === 0)
    {
        user.id = "pending-user";
    }
    if (phase === 3)
    {
        tool.document = { ...tool.document, utf16Length: 0 };
        if (tool.details)
        {
            delete tool.details.summary;
            tool.details.turnDurationMs = 14321;
        }
    }
    const completed = phase === 3 ? [user, tool, answer] : [user, answer, tool, search];
    view.messages = phase === 0 ? [user] : completed;
    view.working = phase < 2;
    view.actions.push({
        id: "stop",
        title: "Stop",
        icon: "square",
        style: "secondary",
        enabled: true,
        allow_default_execution: false,
        group: null
    });
    snapshot.navigation = {
        ...snapshot.navigation,
        revision: snapshot.navigation.revision + 1,
        current: { ...current, revision: current.revision + 1, view: { kind: "conversation", conversation: view } }
    };
    _publish();
}

/**
 * Publish immutable streaming revisions without replacing source identities.
 * @param complete Whether the native turn completed
 * @param repeats Amount of response text in this revision
 */
export function publishSubmissionReply(complete: boolean, repeats = 40): void
{
    const current = snapshot.navigation.current;
    if (current?.view.kind !== "conversation")
    {
        throw new Error("Expected conversation");
    }
    const view = current.view.conversation;
    const id = "submission-answer";
    const text = `The submitted answer stays readable.\n\n${"Stable streaming content. ".repeat(repeats)}`;
    continuousChunks.set(id, [text]);
    if (!view.messages.some(message => message.id === id))
    {
        view.messages.push({
            id,
            role: "assistant",
            severity: null,
            label: null,
            document: {
                id,
                revision: "1",
                utf16Length: text.length,
                lineCount: 3,
                maxLineLength: text.length,
                totalChunks: 1
            }
        });
    }
    const answer = view.messages.find(message => message.id === id);
    if (!answer)
    {
        throw new Error("Missing submission answer");
    }
    answer.document = {
        ...answer.document,
        revision: String(current.revision + 1),
        utf16Length: text.length,
        maxLineLength: text.length
    };
    submissionTexts.set(answer.document.revision, text);
    view.working = !complete;
    current.revision++;
    snapshot.navigation.revision++;
    _publish();
}

Object.assign(window, {
    deferComposerPicker: () =>
    {
        _deferComposerPick = true;
    },
    failComposerPicker: () =>
    {
        if (!_rejectComposerPick)
        {
            throw new Error("No deferred picker is pending");
        }
        _rejectComposerPick(new Error("File no longer exists"));
        _rejectComposerPick = undefined;
        _pendingComposerPick = undefined;
    },
    finishComposerPicker: async () =>
    {
        if (!_pendingComposerPick)
        {
            throw new Error("No deferred picker is pending");
        }
        _pendingComposerPick(_fixtureComposerFiles(["/tmp/late.png"]));
        _pendingComposerPick = undefined;
        _rejectComposerPick = undefined;
    },
    dropComposerFiles: (paths: string[], x: number, y: number) =>
    {
        const current = snapshot.navigation.current;
        if (current?.view.kind !== "conversation")
        {
            return;
        }
        const event: ComposerDropEvent = {
            kind: "files",
            routeId: current.routeId,
            binding: current.view.conversation.binding,
            x,
            y,
            files: _fixtureComposerFiles(paths)
        };
        for (const dropListener of _composerDropListeners)
        {
            dropListener(event);
        }
    }
});
