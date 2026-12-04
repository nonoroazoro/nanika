import type { FixtureView } from "./ConversationFixture";
import type { DetailView } from "../../src/generated/DetailView";
import type { ListItem } from "../../src/generated/ListItem";

type ListFixtureView = Extract<FixtureView, { kind: "list"; }>;

const items: ListItem[] = ([
    ["codex", "Codex", "provider-detected"],
    ["claude", "Claude Code", "provider-detected"],
    ["grok", "Grok", "provider-detected"],
    ["opencode", "OpenCode", "provider-detected"],
    ["cursor", "Cursor", "provider-detected"]
] as const).map(([id, title]): ListItem => ({
    id,
    title,
    subtitle: "1.2.3",
    icon: { package: { path: `assets/providers/${id}.png` } },
    actions: id === "codex"
        ? [{
            id: "chat",
            title: { message: "action-open-conversation" },
            style: "primary",
            enabled: true,
            allow_default_execution: true,
            group: null
        }]
        : []
}));

export const providers: ListFixtureView = {
    kind: "list",
    list: {
        title: { message: "extension-name" },
        has_more: false,
        search_placeholder: { message: "provider-search" },
        search_text: "",
        empty_title: { message: "provider-empty" },
        empty_description: { message: "provider-empty-description" },
        layout: "split",
        collection_id: "providers-1",
        selection: items[0] ? { index: 0, item: items[0] } : null,
        sections: [{ id: "providers", title: null, offset: 0, total: items.length, items }],
        detail: items[0] ? providerDetail(items[0]) : null,
        filter: null
    }
};

/**
 * Mirrors the shared detail pane for a selected provider.
 * @param item Selected provider
 */
export function providerDetail(item: ListItem): DetailView
{
    const name = typeof item.title === "string" ? item.title : item.id;
    return {
        title: null,
        content: {
            kind: "text",
            value: name,
            syntax_highlighting: false,
            document: {
                id: `provider-${item.id}`,
                revision: "1",
                utf16Length: name.length,
                lineCount: 1,
                maxLineLength: name.length,
                totalChunks: 1
            }
        },
        metadata: [
            {
                title: { message: "provider-command" },
                value: `/usr/local/bin/${item.id}`
            },
            {
                title: { message: "provider-version" },
                value: "1.2.3"
            },
            { title: { message: "provider-status" }, value: item.subtitle ?? { message: "context-unknown" } }
        ],
        actions: []
    };
}

export const noProviders: ListFixtureView = {
    kind: "list",
    list: {
        ...providers.list,
        empty_title: { message: "provider-none" },
        empty_description: { message: "provider-none-description" },
        empty_configuration: { title: { message: "action-open-settings" }, directoryKey: null },
        layout: "plain",
        sections: [],
        selection: null,
        detail: null
    }
};

export const loadingProviders: ListFixtureView = {
    kind: "list",
    list: { ...noProviders.list, empty_configuration: undefined, empty_loading: { message: "provider-loading" } }
};
