import type { NanikaBridge } from "../../../src/bridge/NanikaBridge";
import type { ConversationInputSnapshot } from "../../../src/generated/ConversationInputSnapshot";
import type { SearchResult } from "../../../src/generated/SearchResult";
import type { FixtureRoot, FixtureSnapshot, FixtureView } from "../ConversationFixture";

/**
 * Shared mutable session state across composable launcher verification fixture handlers.
 */
export interface LauncherFixtureState
{
    readonly params: URLSearchParams;
    readonly variant: string | null;
    readonly localizedViews: Record<string, FixtureView>;
    readonly results: SearchResult[];
    readonly searchTitles: ReadonlyMap<string, string[]>;
    readonly continuousChunks: Map<string, string[]>;
    readonly submissionTexts: Map<string, string>;
    listener: Parameters<NanikaBridge["openSession"]>[0] | undefined;
    coveredConversation: FixtureSnapshot | null;
    coveredConversationInput: ConversationInputSnapshot | undefined;
    snapshot: FixtureRoot;
    publish(includeResults?: boolean): void;
}
