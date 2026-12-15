import type { FixtureView } from "./ConversationFixture";
import type { DetailView } from "../../src/generated/DetailView";
import type { ListItem } from "../../src/generated/ListItem";

type ListFixtureView = Extract<FixtureView, { kind: "list"; }>;

const items: ListItem[] = [
    {
        id: "codex",
        title: "Codex",
        subtitle: "1.2.3",
        icon: { package: { path: "assets/providers/codex.png" } },
        actions: [{
            id: "chat",
            title: { message: "action-open-conversation" },
            style: "primary",
            enabled: true,
            allow_default_execution: true,
            group: null
        }]
    },
    {
        id: "claude",
        title: "Claude Code",
        subtitle: { message: "provider-subtitle-invalid-override" },
        icon: { package: { path: "assets/providers/claude.png" } },
        actions: []
    },
    {
        id: "antigravity",
        title: "Antigravity",
        subtitle: { message: "provider-subtitle-disabled" },
        icon: { package: { path: "assets/providers/antigravity.png" } },
        muted: true,
        actions: []
    }
];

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
    const details: Record<string, DetailView["metadata"]> = {
        codex: [
            { title: { message: "provider-command" }, value: "/usr/local/bin/codex" },
            { title: { message: "provider-version" }, value: "1.2.3" },
            { title: { message: "provider-status" }, tone: "positive", value: { message: "provider-ready" } }
        ],
        claude: [
            { title: { message: "provider-command" }, value: "/custom/missing/claude" },
            { title: { message: "provider-status" }, tone: "danger", value: { message: "provider-invalid-override" } }
        ],
        antigravity: [
            { title: { message: "provider-status" }, tone: "muted", value: { message: "provider-disabled" } }
        ]
    };
    const metadata = details[item.id] ?? [];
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
        metadata,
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
