import type { ConversationFixture as ConversationView } from "./ConversationFixture";

export const conversation: ConversationView = {
    transcript: { id: "fixture-transcript", revision: 1, count: 0 },
    binding: "fixture-native-session",
    title: "Chat fixture",
    summary: [
        { title: "Directory", value: "~/Workspace/OpenSource/Projects/Project with spaces" },
        { title: "Model", value: "GPT-5.4" },
        { title: "File access", value: "Workspace" }
    ],
    metadata: ([
        ["Directory", "/Users/Example/Workspace/Project with spaces"],
        ["Model", "GPT-5.4"],
        ["Account", "example@example.com"],
        ["Sandbox", "Workspace write"],
        ["Approval", "On request"],
        ["Conversation ID", "01a1cdf7-7c04-7170-95df-0c8ea2b0f2ae"]
    ] as const).map(([title, value]) => ({
        title,
        value,
        copyable: title === "Directory" || title === "Conversation ID"
    })),
    messages: ["user", "assistant"].map((role, index) => ({
        id: String(index),
        role: role as "assistant" | "user",
        severity: null,
        label: role === "user" ? "You" : "Assistant",
        document: {
            id: String(index),
            revision: "1",
            utf16Length: index === 0 ? 12 : 15,
            lineCount: 1,
            maxLineLength: index === 0 ? 12 : 15,
            totalChunks: 1
        }
    })),
    working: false,
    selects: [{
        id: "model",
        summaryIndex: 1,
        title: "Model",
        selectedValue: "gpt-5.4",
        options: [
            { value: "gpt-6.1-sol", title: "GPT-6.1-Sol", group: "GPT-6" },
            { value: "gpt-5.4", title: "GPT-5.4", group: "GPT-5" },
            { value: "gpt-6-astra", title: "GPT-6-Astra", group: "GPT-6" },
            { value: "gpt-5.3", title: "GPT-5.3", group: "GPT-5" }
        ],
        enabled: true
    }],
    composer: {
        id: "composer",
        actionId: "send",
        placeholder: "Message",
        completions: ["/rename ", "/permissions"],
        maxChars: 32768
    },
    rename: { id: "rename", actionId: "rename", placeholder: "Conversation title", maxChars: 256 },
    actions: [
        {
            id: "providers",
            title: "Switch provider",
            style: "secondary" as const,
            enabled: true,
            allow_default_execution: false,
            group: null
        },
        ...([
            ["send", "Send", "arrow-up"],
            ["new", "New conversation", "plus"],
            ["rename", "Rename", "pencil"],
            ["history", "History", "history"]
        ] as const).map(([id, title, icon]) => ({
            id,
            title,
            icon,
            style: "secondary" as const,
            enabled: true,
            allow_default_execution: false,
            group: null
        }))
    ],
    disabledReason: null,
    operation: null,
    permissions: [{
        id: "read-file",
        description: { message: "permission-command" },
        details:
            "command:\nprintf NANIKA_APPROVED > permission-allowed.txt\n\ncwd:\n/Users/Example/Workspace/Project with spaces",
        options: [
            { id: "allow", title: { message: "permission-allow-once" } },
            { id: "always", title: "Yes, and don't ask again for commands that start with printf NANIKA_APPROVED" },
            { id: "deny", title: "Deny" }
        ]
    }]
};

// ASCII fixtures deliberately cross the transport boundary without changing their prefix.
const longReply = `How can I help? More text here\n${"A line of streamed text.\n".repeat(720)}`;
export const conversationText: Record<string, string> = {
    "1": "How can I help?",
    "2": "How can I help? More text here",
    "3": `${longReply}LONG_REPLY_READY`,
    "4": `${longReply}LONG_REPLY_READY More streamed text. LONG_REPLY_EXTENDED`
};

export const historyPrompts: Record<string, string> = {
    "prompt-old": "Earlier prompt 中文",
    "prompt-long": `${"a".repeat(17000)}HISTORY_END`,
    "prompt-new": "Recent prompt 中文"
};

const sendAction = conversation.actions.find(action => action.id === "send");
if (!sendAction)
{
    throw new Error("Conversation fixture is missing its send action");
}
export const setupConversation: ConversationView = {
    ...conversation,
    title: "Codex",
    selects: [],
    summary: [],
    metadata: [],
    messages: [],
    permissions: [],
    rename: null,
    setup: {
        title: { message: "setup-directory-title" },
        description: { message: "setup-directory-description" },
        primaryActionId: "use-default-directory",
        secondaryActionIds: ["history"]
    },
    actions: [
        { ...sendAction, enabled: false },
        { ...sendAction, id: "use-default-directory", title: { message: "conversation-new" } },
        { ...sendAction, id: "history", icon: "history", title: { message: "action-open-history" } }
    ],
    disabledReason: { message: "setup-directory-status" }
};
