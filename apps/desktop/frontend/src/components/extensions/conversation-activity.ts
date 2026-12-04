import type { ConversationMessage } from "../../generated/ConversationMessage";

/**
 * Identify provider-declared intermediate output without interpreting CLI text.
 * @param message Native message presentation
 */
export function isConversationActivity(message: ConversationMessage): boolean
{
    return !message.explanation
        && (message.role === "tool" || (message.role === "assistant" && message.details?.activity === true));
}
