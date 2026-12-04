import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { expect, test } from "vitest";

import { conversationRows, groupConversationActivity } from "./full-projection-baseline";
import { ConversationTimeline } from "../../../src/components/extensions/ConversationTimeline.svelte";
import { VirtualLayout } from "../../../src/components/virtual/VirtualLayout";
import { richConversation } from "../../../verification/fixtures/conversation-rich";

// Measurements are opt-in and never run during ordinary checks.
test.skipIf(!process.env.NANIKA_MEASURE_TRANSCRIPT)("compare full projection with incremental updates", () =>
{
    const user = richConversation.messages[0];
    const answer = richConversation.messages[3];
    assert.ok(user && answer);
    const messages = Array.from({ length: 10_000 }, (_, index) => ({
        ...(index % 2 === 0 ? user : answer),
        id: `message-${index}`,
        document: { ...user.document, id: `document-${index}` },
        details: undefined
    }));
    const timeline = new ConversationTimeline();
    timeline.apply({
        reset: true,
        entries: messages.map((message, ordinal) => ({ ordinal, message, preview: "Question" })),
        count: messages.length
    });
    const layout = new VirtualLayout();
    const unsubscribe = timeline.rows.subscribe((index, removed, rows, reset) =>
    {
        const items = rows.map(row => ({ key: row.key, height: 80 }));
        if (reset)
        {
            layout.reset(items);
        }
        else
        {
            layout.splice(index, removed, items);
        }
    });
    const oldLayout = new VirtualLayout();
    const measure = (incremental: boolean) =>
    {
        const times: number[] = [];
        for (let run = 0; run < 120; run++)
        {
            const ordinal = messages.length - 1;
            const previous = messages[ordinal];
            assert.ok(previous);
            const message = {
                ...previous,
                document: { ...previous.document, revision: String(run + 2) }
            };
            messages[ordinal] = message;
            const start = performance.now();
            if (incremental)
            {
                timeline.apply({ reset: false, entries: [{ ordinal, message, preview: "" }], count: messages.length });
            }
            else
            {
                const turns = groupConversationActivity(messages);
                const rows = conversationRows(messages, turns).filter(row =>
                {
                    return row.kind === "message" || row.turn.activity.length > 0;
                });
                oldLayout.reset(rows.map(row => ({ key: row.key, height: 80 })));
            }
            if (run >= 20)
            {
                times.push(performance.now() - start);
            }
        }
        times.sort((a, b) => a - b);
        return { medianMs: times[50], p95Ms: times[95], samples: times.length };
    };
    const before = measure(false);
    const after = measure(true);
    expect(layout.length).toBe(10_000);
    writeFileSync(
        "target/transcript-incremental-measurement.json",
        JSON.stringify(
            {
                records: messages.length,
                before,
                after,
                environment: "Vitest JavaScript projection and height indexing, not native frame performance"
            },
            null,
            2
        )
    );
    unsubscribe();
});
