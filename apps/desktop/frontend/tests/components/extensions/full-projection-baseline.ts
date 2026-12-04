import { isConversationActivity } from "../../../src/components/extensions/conversation-activity";

import type { ConversationRow } from "../../../src/components/extensions/ConversationRow";
import type { ConversationTurn } from "../../../src/components/extensions/ConversationTurn";
import type { ConversationMessage } from "../../../src/generated/ConversationMessage";

/**
 * Index execution disclosures without changing the source transcript order.
 * A user message provides a stable key before the provider publishes its first activity item.
 * @param messages Ordered transcript window
 */
export function groupConversationActivity(messages: ConversationMessage[]): ConversationTurn[]
{
    const turns: ConversationTurn[] = [];
    const nativeTurns = new Map<string, ConversationTurn>();
    const identities = new Map<ConversationTurn, string>();
    let current: ConversationTurn | undefined;
    for (const message of messages)
    {
        const native = message.details?.turnId;
        let turn = native ? nativeTurns.get(native) : undefined;
        if (!turn)
        {
            if (
                !current || message.role === "user"
                || (native && identities.has(current) && identities.get(current) !== native)
            )
            {
                current = {
                    id: message.document.id,
                    beforeMessageId: null,
                    activity: [],
                    messages: [],
                    durationMs: null
                };
                turns.push(current);
            }
            turn = current;
            if (native)
            {
                nativeTurns.set(native, turn);
                identities.set(turn, native);
            }
        }
        turn.messages.push(message);
        if (
            isConversationActivity(message) && (message.document.utf16Length > 0
                || message.details?.summary || message.details?.attachments.length)
        )
        {
            turn.activity.push(message);
        }
        if (message.role !== "user" && turn.beforeMessageId === null)
        {
            turn.beforeMessageId = message.id;
        }
    }

    for (const turn of turns)
    {
        const items = turn.messages;
        const nativeIds = new Set(items.map(message => message.details?.turnId).filter(Boolean));
        // Multiple native turns may follow one prompt. Their durations can overlap; never sum them.
        if (nativeIds.size <= 1)
        {
            turn.durationMs = items.find(message => message.details?.turnDurationMs != null)?.details?.turnDurationMs
                ?? null;
        }
    }
    return turns;
}

/**
 * Keep activity and message DOM in one keyed list as the first native events arrive.
 * @param messages Original provider order
 * @param turns Execution metadata for this window
 */
export function conversationRows(messages: ConversationMessage[], turns: ConversationTurn[]): ConversationRow[]
{
    const rows: ConversationRow[] = [];
    const anchors = new Map(
        turns.filter(turn => turn.beforeMessageId !== null).map(turn => [turn.beforeMessageId, turn])
    );
    const activity = (turn: ConversationTurn): ConversationRow => ({
        key: `activity:${turn.id}`,
        kind: "activity",
        turn
    });
    for (const message of messages)
    {
        const turn = anchors.get(message.id);
        if (turn)
        {
            rows.push(activity(turn));
        }
        if (!isConversationActivity(message))
        {
            const owner = turns.find(candidate => candidate.messages.includes(message));
            if (!owner)
            {
                throw new Error("Missing baseline turn owner");
            }
            rows.push({ key: `message:${message.document.id}`, kind: "message", turnId: owner.id, message });
        }
    }
    for (const turn of turns)
    {
        if (turn.beforeMessageId === null)
        {
            rows.push(activity(turn));
        }
    }
    return rows;
}
