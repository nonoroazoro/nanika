import type { ConversationView } from "../../src/generated/ConversationView";

export const conversationView: ConversationView = {
    binding: "session-binding",
    title: "Conversation",
    metadata: [],
    transcript: { id: "transcript", revision: 1, count: 0 },
    working: false,
    selects: [],
    composer: { id: "composer", actionId: "send", placeholder: "Message", maxChars: 32768 },
    rename: null,
    actions: [{
        id: "send",
        title: "Send",
        style: "primary",
        enabled: true,
        allow_default_execution: true,
        group: null
    }],
    disabledReason: null,
    operation: null,
    permissions: [{
        id: "permission-1",
        description: "Read this file?",
        details: null,
        options: [{ id: "allow", title: "Allow once", tone: "allow" }]
    }]
};
