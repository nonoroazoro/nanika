import type { ConversationMessage } from "../../src/generated/ConversationMessage";
import type { ConversationView } from "../../src/generated/ConversationView";
import type { ExtensionViewSnapshot } from "../../src/generated/ExtensionViewSnapshot";
import type { View } from "../../src/generated/View";
import type { RootSearchSnapshot } from "../../src/types/RootSearchSnapshot";

/** The fixture backend owns records; only the transcript source is consumed by the UI. */
export type ConversationFixture = { messages: ConversationMessage[]; } & ConversationView;
export type FixtureView =
    | { conversation: ConversationFixture; kind: "conversation"; }
    | Exclude<View, { kind: "conversation"; }>;
export type FixtureSnapshot = { view: FixtureView; } & Omit<ExtensionViewSnapshot, "view">;
export type FixtureRoot = {
    navigation: { current: FixtureSnapshot | null; } & Omit<RootSearchSnapshot["navigation"], "current">;
} & Omit<RootSearchSnapshot, "navigation">;
