import type { conversation } from "../conversation";

/**
 * Imperative scenario controls exposed by the verification launcher bridge.
 */
export interface LauncherFixtureControls
{
    allowTextRead(): void;
    failNextConfigurationSave(): void;
    changeLauncherLanguage(locale: "en" | "zh-Hans"): void;
    setCatalogWarning(enabled: boolean): void;
    completeViewFailure(): void;
    completeConversationRestore(working?: boolean): void;
    publishConversationFeedback(ready: boolean): void;
    publishConversationStatus(status: "failed" | "interrupted" | "setup" | "signin" | "writer"): void;
    publishContinuousTranscript(
        items: Array<{
            details?: typeof conversation.messages[number]["details"];
            id: string;
            role: "assistant" | "system" | "tool" | "user";
            text: string;
        }>
    ): void;
    publishActivityPhase(phase: 0 | 1 | 2 | 3): void;
    publishSubmissionReply(complete: boolean, repeats?: number): void;
}
