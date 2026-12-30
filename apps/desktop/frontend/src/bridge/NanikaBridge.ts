import type { Action } from "../generated/Action";
import type { ApplicationSnapshot } from "../generated/ApplicationSnapshot";
import type { ComposerDropEvent } from "../generated/ComposerDropEvent";
import type { ConfigurationMenu } from "../generated/ConfigurationMenu";
import type { ConfigurationMenuOperation } from "../generated/ConfigurationMenuOperation";
import type { ConfigurationMenuRequest } from "../generated/ConfigurationMenuRequest";
import type { ContextMenuRequest } from "../generated/ContextMenuRequest";
import type { ConversationPromptPart } from "../generated/ConversationPromptPart";
import type { InvokeCandidateRequest } from "../generated/InvokeCandidateRequest";
import type { LifecycleFailure } from "../generated/LifecycleFailure";
import type { LocalizationResourceRequest } from "../generated/LocalizationResourceRequest";
import type { OpenLocalFileRequest } from "../generated/OpenLocalFileRequest";
import type { PickComposerFilesRequest } from "../generated/PickComposerFilesRequest";
import type { PreparedResources } from "../generated/PreparedResources";
import type { PublishQueryRequest } from "../generated/PublishQueryRequest";
import type { ReadTextRequest } from "../generated/ReadTextRequest";
import type { SourceChunk } from "../generated/SourceChunk";
import type { TextChunk } from "../generated/TextChunk";
import type { TextRead } from "../generated/TextRead";
import type { ViewEventReceipt } from "../generated/ViewEventReceipt";
import type { ReadResultsRequest } from "../types/ReadResultsRequest";
import type { RootSearchSnapshot } from "../types/RootSearchSnapshot";
import type { ViewInteractionRequest } from "../types/ViewInteractionRequest";

export interface NanikaBridge
{
    readResources(request: Extract<LocalizationResourceRequest, { surface: "launcher"; }>): Promise<PreparedResources>;
    readConfigurationMenu(request: ConfigurationMenuRequest): Promise<ConfigurationMenu>;
    invokeConfigurationMenu(request: ConfigurationMenuRequest, operation: ConfigurationMenuOperation): Promise<void>;
    readText(
        request: { read: TextRead; } & Omit<ReadTextRequest, "read">
    ): Promise<TextChunk>;
    readSource(request: ReadTextRequest): Promise<SourceChunk>;

    /**
     * Read physical-key labels for primary-modifier chords. Keys are UI Events codes.
     */
    readKeyboardLayout(): Promise<Record<string, string>>;
    readContextMenu(request: ContextMenuRequest): Promise<Action[]>;
    invokeContextMenu(
        request: ContextMenuRequest,
        actionId: string,
        confirmed: boolean,
        disableConfirmation?: boolean
    ): Promise<ViewEventReceipt | null>;
    openSession(
        listener: (snapshot: RootSearchSnapshot) => Promise<void> | void,
        onError: (error: unknown) => void
    ): Promise<ApplicationSnapshot>;
    closeSession(sessionId: number): Promise<void>;
    readStartupDiagnostic(sessionId: number): Promise<LifecycleFailure>;
    readResults(request: ReadResultsRequest): Promise<void>;
    publishQuery(request: PublishQueryRequest): Promise<void>;
    invokeCandidate(request: InvokeCandidateRequest): Promise<number>;
    viewEvent(request: ViewInteractionRequest): Promise<ViewEventReceipt>;
    pickComposerFiles(
        request: PickComposerFilesRequest
    ): Promise<Array<Extract<ConversationPromptPart, { kind: "file"; }>>>;
    openLocalFile(request: OpenLocalFileRequest): Promise<void>;
    subscribeComposerDrops(listener: (event: ComposerDropEvent) => void): () => void;
    dismissLauncher(): Promise<void>;
    openSettings(extensionId?: string): Promise<void>;
}
