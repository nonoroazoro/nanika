import applicationIcon from "../../../../../extensions/built-in/application/assets/icon.png?url";
import { ResourceSet } from "../../../src/localization/ResourceSet";
import { conversation, setupConversation } from "../conversation";
import { configConversation, configMultiConversation } from "../conversation-config";
import { richConversation } from "../conversation-rich";
import { systemResources, systemScope } from "../localization";
import { loadingProviders, noProviders, providers } from "../providers";
import { clipboard } from "../settings";
import { localizedFiles, localizedList, longLabels, textReadFailure } from "../view";

import type { SearchResult } from "../../../src/generated/SearchResult";
import type { FixtureRoot, FixtureView } from "../ConversationFixture";

/**
 * Build initial search catalog, localized view map, and root snapshot for a URL query string.
 * @param search URL query string containing optional state and platform flags
 */
export function createCatalogState(search: string): {
    initialSnapshot: FixtureRoot;
    localizedViews: Record<string, FixtureView>;
    params: URLSearchParams;
    results: SearchResult[];
    searchTitles: ReadonlyMap<string, string[]>;
    variant: string | null;
}
{
    const params = new URLSearchParams(search);
    const variant = params.get("state");
    const localizedViews: Record<string, FixtureView> = {
        "chat-providers": providers,
        "chat-providers-empty": noProviders,
        "chat-providers-loading": loadingProviders,
        "conversation-setup": { kind: "conversation", conversation: setupConversation },
        "conversation-setup-loading": {
            kind: "conversation",
            conversation: {
                ...setupConversation,
                setup: {
                    title: { message: "setup-directory-title" },
                    primaryActionId: "use-default-directory",
                    secondaryActionIds: ["history"],
                    recentLoading: { message: "setup-recent-title" }
                }
            }
        },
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
        "conversation-config": { kind: "conversation", conversation: configConversation },
        "conversation-config-multi": { kind: "conversation", conversation: configMultiConversation },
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
            extensionId: "nanika.clipboard",
            subtitle: { kind: "label", text: "Clipboard" },
            icon: { kind: "image", url: clipboard.iconUrl },
            entryType: "view"
        },
        {
            title: { message: "action-trash-empty-title" },
            extensionId: "nanika.system",
            subtitle: { kind: "label", text: { message: "extension-name" } },
            icon: { kind: "symbol", name: "trash" },
            entryType: "action"
        },
        {
            title: { message: "action-trash-open-title" },
            extensionId: "nanika.system",
            subtitle: { kind: "label", text: { message: "extension-name" } },
            icon: { kind: "symbol", name: "folder-open" },
            entryType: "action"
        },
        {
            title: variant === "isolated-title"
                ? "shortcut\u206842\u2069"
                : "A long application name for overflow and truncation verification",
            extensionId: "nanika.application",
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
                    confirmation_description: { message: "action-trash-empty-confirmation-description" },
                    confirmation_skippable: true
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

    const initialSnapshot: FixtureRoot = {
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
        navigation: { revision: 1, routeIds: [], current: null, error: null }
    };

    return { params, variant, localizedViews, results, searchTitles, initialSnapshot };
}

/**
 * Create a bounded prefix of history list items for pagination and search verification.
 * @param total Number of synthetic history rows to populate
 */
export function historyPrefix(total: number): FixtureView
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
