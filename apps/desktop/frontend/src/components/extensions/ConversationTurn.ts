import type { ConversationMessage } from "../../generated/ConversationMessage";

/** A presentation-only reply boundary. Native messages remain the source of truth. */
export interface ConversationTurn
{
    id: string;
    beforeMessageId: string | null;
    activity: ConversationMessage[];
    messages: ConversationMessage[];
    durationMs: number | null;
}
