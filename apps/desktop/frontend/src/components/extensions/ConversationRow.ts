import type { ConversationTurn } from "./ConversationTurn";
import type { ConversationMessage } from "../../generated/ConversationMessage";

/** Stable renderer entries; source message IDs remain available for navigation. */
export type ConversationRow =
    | { key: string; kind: "activity"; turn: ConversationTurn; }
    | { key: string; kind: "message"; message: ConversationMessage; turnId: string; };
