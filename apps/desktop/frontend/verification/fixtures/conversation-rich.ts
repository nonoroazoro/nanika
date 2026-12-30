import { conversation } from "./conversation";

import type { ConversationFixture as ConversationView } from "./ConversationFixture";
import type { TextDocument } from "../../src/generated/TextDocument";

export const richText: Record<string, string> = {
    "rich-empty": "",
    "rich-user": "Please inspect this image.",
    "rich-assistant": "First paragraph with **strong text**.\n\nSecond paragraph remains selectable.",
    "rich-search": '{"arguments":{"query":"native timing"},"result":"raw payload"}',
    "rich-tool": "rg needle\nsource.rs:42:needle\nExit code: 0",
    "rich-image":
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGMwq/0PRAwQCgAsYgbJo2jMvwAAAABJRU5ErkJggg==",
    "rich-invalid": "file:///not-authorized.png"
};
function _document(id: string): TextDocument
{
    const text = richText[id];
    if (text === undefined)
    {
        throw new Error("Missing rich fixture document");
    }
    return {
        id,
        revision: "1",
        utf16Length: text.length,
        lineCount: text.split("\n").length,
        maxLineLength: Math.max(...text.split("\n").map(line => line.length)),
        totalChunks: 1
    };
}
export const richConversation: ConversationView = {
    ...conversation,
    permissions: [],
    messages: [
        {
            id: "rich-user",
            role: "user",
            document: _document("rich-user"),
            severity: null,
            label: null,
            details: {
                activity: false,
                timestamp: 1700000000,
                durationMs: null,
                attachments: [
                    { label: "Fixture image", source: _document("rich-image") },
                    { label: "Unavailable fixture", source: _document("rich-invalid") }
                ]
            }
        },
        {
            id: "rich-tool",
            role: "tool",
            document: _document("rich-tool"),
            severity: null,
            label: null,
            details: {
                activity: true,
                timestamp: null,
                durationMs: 1250,
                turnId: "rich-turn",
                turnDurationMs: 58123,
                summary: "Ran rg needle",
                attachments: []
            }
        },
        {
            id: "rich-search",
            role: "tool",
            document: _document("rich-search"),
            severity: "error",
            label: "Completed",
            details: {
                activity: true,
                timestamp: null,
                durationMs: 600,
                turnId: "rich-turn",
                turnDurationMs: 58123,
                summary: "Searched native timing",
                attachments: []
            }
        },
        {
            id: "rich-assistant",
            role: "assistant",
            document: _document("rich-assistant"),
            severity: null,
            label: null,
            details: { activity: false, timestamp: 1700000002, durationMs: null, attachments: [] }
        }
    ]
};
