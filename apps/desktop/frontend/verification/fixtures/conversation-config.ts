import { conversation } from "./conversation";

import type { ConversationFixture as ConversationView } from "./ConversationFixture";
import type { ConversationSelect } from "../../src/generated/ConversationSelect";

export const effortControl: ConversationSelect = {
    id: "thought_level",
    title: "Thinking Level",
    selectedValue: "high",
    presentation: "scale",
    group: "model",
    options: [
        { value: "low", title: "Low" },
        { value: "medium", title: "Medium" },
        { value: "high", title: "High" },
        { value: "xhigh", title: "Extra" }
    ],
    enabled: true
};

export const executorControl: ConversationSelect = {
    id: "executor",
    title: "Executor",
    selectedValue: "gemini-pro-orchestrator-neon",
    presentation: "segmented",
    group: "model",
    options: [
        { value: "gemini-pro-orchestrator-neon", title: "Neon" },
        { value: "gemini-pro-orchestrator", title: "Carbon" },
        { value: "gemini-pro-orchestrator-argon", title: "Argon" }
    ],
    enabled: true
};

const reviewControl: ConversationSelect = {
    id: "review",
    title: "Review",
    selectedValue: "balanced",
    presentation: "segmented",
    group: "model",
    options: [
        { value: "off", title: "Off" },
        { value: "balanced", title: "Balanced" },
        { value: "strict", title: "Strict" }
    ],
    enabled: true
};

const modeControl: ConversationSelect = {
    id: "mode",
    title: "Mode",
    selectedValue: "default",
    presentation: "select",
    options: [
        { value: "default", title: "Default" },
        { value: "accept-edits", title: "Accept edits" },
        { value: "auto", title: "Auto" },
        { value: "plan", title: "Plan" }
    ],
    enabled: true
};

export const configConversation: ConversationView = {
    ...conversation,
    permissions: [],
    selects: [
        {
            id: "model",
            summaryIndex: 1,
            title: "Model",
            selectedValue: "gemini-4-neon",
            presentation: "select",
            group: "model",
            options: [
                { value: "gemini-4-neon", title: "Gemini 4 Neon", group: "Gemini" },
                { value: "gemini-4-carbon", title: "Gemini 4 Carbon", group: "Gemini" },
                { value: "gemini-4-hydrogen", title: "Gemini 4 Hydrogen", group: "Gemini" },
                { value: "__orchestrator__", title: "Orchestrator", group: "Orchestrator" },
                { value: "claude-opus-5-5", title: "Claude Opus 5.5", group: "Claude" },
                { value: "claude-sonnet-5-5", title: "Claude Sonnet 5.5", group: "Claude" },
                { value: "claude-haiku-5-5", title: "Claude Haiku 5.5", group: "Claude" }
            ],
            enabled: true
        },
        effortControl,
        modeControl
    ]
};

export const configMultiConversation: ConversationView = {
    ...conversation,
    permissions: [],
    selects: [
        {
            id: "planner_model",
            summaryIndex: 1,
            title: "Planner",
            selectedValue: "gemini-4-pro",
            presentation: "select",
            group: "model",
            options: [
                { value: "gemini-4-pro", title: "Gemini 4 Pro", group: "Gemini" },
                { value: "claude-4-opus", title: "Claude 4 Opus", group: "Claude" }
            ],
            enabled: true
        },
        {
            id: "executor_model",
            title: "Executor",
            selectedValue: "gemini-4-neon",
            presentation: "select",
            group: "model",
            options: [
                { value: "gemini-4-neon", title: "Gemini 4 Neon" },
                { value: "gemini-4-carbon", title: "Gemini 4 Carbon" },
                { value: "gemini-4-argon", title: "Gemini 4 Argon" }
            ],
            enabled: true
        },
        { ...effortControl, id: "effort", title: "Effort" },
        reviewControl,
        { ...modeControl, selectedValue: "auto" }
    ]
};
