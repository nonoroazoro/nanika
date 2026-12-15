import { historyPrefix } from "./catalog";
import { DETAIL_TEXT_BATCH_CHARS } from "../../../src/generated/limits";
import { conversation, conversationText, historyPrompts, setupConversation } from "../conversation";
import { effortControl, executorControl } from "../conversation-config";
import { richConversation, richText } from "../conversation-rich";
import { loadingProviders, providers } from "../providers";

import type { LauncherFixtureControls } from "./LauncherFixtureControls";
import type { LauncherFixtureState } from "./LauncherFixtureState";
import type { NanikaBridge } from "../../../src/bridge/NanikaBridge";
import type { ViewEventReceipt } from "../../../src/generated/ViewEventReceipt";
import type { ViewInteractionRequest } from "../../../src/types/ViewInteractionRequest";

type ConversationFixtureControls = Pick<
    LauncherFixtureControls,
    | "completeConversationRestore"
    | "publishActivityPhase"
    | "publishContinuousTranscript"
    | "publishConversationFeedback"
    | "publishConversationStatus"
    | "publishSubmissionReply"
>;

/**
 * Create conversation event, source read, and live streaming controls for the launcher fixture.
 * @param state Shared launcher fixture session state
 * @param readFallbackText Text reader handling non-conversation list/detail fixture variants
 */
export function createConversationFixture(
    state: LauncherFixtureState,
    readFallbackText: NanikaBridge["readText"]
): {
    controls: ConversationFixtureControls;
    handleEvent(request: ViewInteractionRequest): Promise<ViewEventReceipt | null>;
    readSource: NanikaBridge["readSource"];
    readText: NanikaBridge["readText"];
}
{
    let conversationReadFailed = false;
    let lastExecutorValue = executorControl.selectedValue;

    const readText: NanikaBridge["readText"] = async request =>
    {
        if (request.read.documentId === "submission-answer")
        {
            const value = state.submissionTexts.get(request.read.revision);
            if (value === undefined)
            {
                throw new Error("Unknown submission revision");
            }
            return { ...request.read, value };
        }
        if (state.variant === "conversation-rich")
        {
            const text = richText[request.read.documentId];
            if (text === undefined)
            {
                throw new Error("Unknown rich document");
            }
            return { ...request.read, value: text };
        }
        if (state.variant === "conversation" && request.read.documentId === "0" && !conversationReadFailed)
        {
            conversationReadFailed = true;
            throw new Error("Message read unavailable");
        }
        if (
            state.variant === "conversation" || state.variant === "conversation-loading"
            || state.variant === "conversation-submit" || state.variant === "conversation-config"
            || state.variant === "conversation-config-multi"
        )
        {
            if (request.read.revision !== "1")
            {
                await new Promise(resolve =>
                {
                    setTimeout(resolve, 180);
                });
            }
            const chunks = state.continuousChunks.get(request.read.documentId);
            if (chunks)
            {
                const value = chunks[request.read.index];
                if (value === undefined)
                {
                    throw new Error("Unknown text chunk");
                }
                return { ...request.read, value };
            }
            let text = historyPrompts[request.read.documentId] ?? conversationText[request.read.revision];
            if (request.read.documentId === "0")
            {
                text = "Hello there!";
            }
            else if (request.read.documentId === "cli-error")
            {
                text = "401 Unauthorized: CLI request failed";
            }
            else if (request.read.documentId === "writer-error")
            {
                text = "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer";
            }
            else if (request.read.documentId === "feedback")
            {
                text = request.read.revision === "0" ? "" : "Reply started.";
            }
            if (text === undefined)
            {
                throw new Error("Missing conversation text revision");
            }
            const start = request.read.index * DETAIL_TEXT_BATCH_CHARS;
            return { ...request.read, value: text.slice(start, start + DETAIL_TEXT_BATCH_CHARS) };
        }
        return await readFallbackText(request);
    };

    const readSource: NanikaBridge["readSource"] = async request =>
    {
        if (request.read.kind === "text")
        {
            return { kind: "text", chunk: await readText({ ...request, read: request.read.read }) };
        }
        const read = request.read.read;
        const view = state.snapshot.navigation.current?.view;
        if (view?.kind !== "conversation")
        {
            throw new Error("Transcript unavailable");
        }
        if (read.kind === "text")
        {
            return { kind: "text", chunk: await readText({ ...request, read: read.read }) };
        }
        const entries = await Promise.all(
            view.conversation.messages.slice(read.offset, read.offset + 64).map(async (message, index) =>
            {
                let preview = "";
                if (message.role === "user")
                {
                    // The index preview is independent of the intentionally failing body read.
                    if (message.document.id === "0")
                    {
                        preview = "Hello there!";
                    }
                    else
                    {
                        preview = (await readText({
                            ...request,
                            read: { documentId: message.document.id, revision: message.document.revision, index: 0 }
                        })).value.slice(0, 256);
                    }
                }
                return { ordinal: read.offset + index, message: structuredClone(message), preview };
            })
        );
        const next = read.offset + entries.length;
        return {
            kind: "transcript",
            source: read.source,
            offset: read.offset,
            entries,
            next: next < view.conversation.messages.length ? next : null
        };
    };

    const handleEvent = async (request: ViewInteractionRequest): Promise<ViewEventReceipt | null> =>
    {
        const current = state.snapshot.navigation.current;
        if (
            current?.view.kind !== "conversation" || request.operation.kind !== "event"
            || request.operation.event.kind !== "conversation"
        )
        {
            return null;
        }
        const submitted = request.operation.event.event;
        if (submitted.kind === "promptSubmitted")
        {
            Object.assign(window, { lastComposerSubmission: submitted });
        }
        const event = submitted.kind === "promptSubmitted"
            ? {
                ...submitted,
                kind: "textSubmitted" as const,
                text: submitted.parts.map(part => (part.kind === "text" ? part.text : part.name)).join("")
            }
            : submitted;
        if (event.kind === "actionInvoked" && event.action_id === "new")
        {
            const view = structuredClone(current.view.conversation);
            view.binding = `new-${current.revision}`;
            view.messages = [];
            view.working = false;
            view.permissions = [];
            view.operation = null;
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                revision: state.snapshot.navigation.revision + 1,
                current: {
                    ...current,
                    revision: current.revision + 1,
                    view: { kind: "conversation", conversation: view }
                },
                conversationInput: {
                    routeId: current.routeId,
                    binding: view.binding,
                    nextSubmission: 1,
                    consumedPermissions: []
                }
            };
            state.publish();
            return { viewRevision: current.revision + 1, navigationRevision: state.snapshot.navigation.revision };
        }
        if (event.kind === "actionInvoked" && (event.action_id === "history" || event.action_id === "providers"))
        {
            state.coveredConversation = current;
            state.coveredConversationInput = {
                routeId: current.routeId,
                binding: event.binding,
                nextSubmission: event.submission_id + 1,
                consumedPermissions: state.snapshot.navigation.conversationInput?.consumedPermissions ?? []
            };
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                revision: state.snapshot.navigation.revision + 1,
                routeIds: [current.routeId, 2],
                current: {
                    ...current,
                    routeId: 2,
                    viewId: event.action_id === "providers" ? "providers" : "conversation.history",
                    revision: 1,
                    view: event.action_id === "providers"
                        ? structuredClone(
                            state.variant === "conversation-providers-loading" ? loadingProviders : providers
                        )
                        : {
                            kind: "list",
                            list: {
                                title: "History",
                                has_more: false,
                                search_placeholder: "Search history",
                                search_text: "",
                                empty_title: "No previous conversations",
                                empty_description: "Return to continue your draft.",
                                layout: "plain",
                                sections: [],
                                collection_id: "fixture.history",
                                selection: null,
                                detail: null,
                                filter: null
                            }
                        }
                }
            };
            if (state.variant === "conversation-refinements" && event.action_id === "history")
            {
                const opened = state.snapshot.navigation.current;
                if (opened)
                {
                    opened.view = historyPrefix(15);
                }
            }
            delete state.snapshot.navigation.conversationInput;
            state.publish();
            return { viewRevision: current.revision, navigationRevision: state.snapshot.navigation.revision };
        }
        const updated = { ...current.view.conversation };
        if (event.kind === "optionSelected")
        {
            if (state.variant === "conversation-config" && event.control_id === "executor")
            {
                lastExecutorValue = event.value;
            }
            updated.selects = updated.selects.map(select =>
            {
                return select.id === event.control_id ? { ...select, selectedValue: event.value } : select;
            });
            if (state.variant === "conversation-config" && event.control_id === "model")
            {
                updated.selects = updated.selects.filter(
                    select => select.id !== "thought_level" && select.id !== "executor"
                );
                const modelIndex = updated.selects.findIndex(select => select.id === "model");
                if (event.value === "__orchestrator__")
                {
                    updated.selects.splice(modelIndex + 1, 0, {
                        ...executorControl,
                        selectedValue: lastExecutorValue
                    });
                }
                else if (event.value !== "claude-haiku-5-5")
                {
                    updated.selects.splice(modelIndex + 1, 0, effortControl);
                }
            }
            updated.operation = { submissionId: event.submission_id, state: { kind: "completed" } };
            state.snapshot.navigation.conversationInput = {
                routeId: current.routeId,
                binding: updated.binding,
                nextSubmission: event.submission_id + 1,
                consumedPermissions: []
            };
        }
        if (
            state.variant === "conversation-submit" && event.kind === "textSubmitted" && event.control_id === "composer"
        )
        {
            const id = `submitted-${event.submission_id}`;
            state.continuousChunks.set(id, [event.text]);
            historyPrompts[id] = event.text;
            updated.messages = [...updated.messages, {
                id,
                role: "user",
                severity: null,
                label: null,
                document: {
                    id,
                    revision: "1",
                    utf16Length: event.text.length,
                    lineCount: event.text.split("\n").length,
                    maxLineLength: event.text.length,
                    totalChunks: 1
                }
            }];
            updated.working = true;
            updated.operation = { submissionId: event.submission_id, state: { kind: "admitted" } };
            state.snapshot.navigation.current = {
                ...current,
                revision: current.revision + 1,
                view: { kind: "conversation", conversation: updated }
            };
            state.snapshot.navigation.conversationInput = {
                routeId: current.routeId,
                binding: updated.binding,
                nextSubmission: event.submission_id + 1,
                consumedPermissions: []
            };
            state.snapshot.navigation.revision++;
            state.publish();
            await new Promise(resolve =>
            {
                setTimeout(resolve, 300);
            });
            return { viewRevision: current.revision + 1, navigationRevision: state.snapshot.navigation.revision };
        }
        if (event.kind === "textSubmitted" && event.control_id === "composer")
        {
            state.snapshot.navigation = {
                ...state.snapshot.navigation,
                revision: state.snapshot.navigation.revision + 1,
                current: {
                    ...current,
                    revision: current.revision + 1,
                    view: { kind: "conversation", conversation: { ...updated, working: true } }
                }
            };
            state.snapshot.textInvalidations = [{
                extensionId: current.extensionId,
                instanceId: current.instanceId,
                text: { documents: null }
            }];
            state.publish();
            state.snapshot.textInvalidations = [];
            await new Promise(resolve =>
            {
                setTimeout(resolve, 300);
            });
        }
        const isSetupAction = event.kind === "actionInvoked"
            && (event.action_id === "use-default-directory" || event.action_id.startsWith("setup-recent-"));
        if (isSetupAction)
        {
            if (event.action_id === "use-default-directory")
            {
                document.documentElement.dataset.defaultDirectoryChosen = "true";
            }
            else
            {
                document.documentElement.dataset.recentSessionChosen = event.action_id;
            }
            delete updated.setup;
            const keepAction = (id: string): boolean =>
                id !== "use-default-directory" && !id.startsWith("setup-recent-");
            updated.actions = updated.actions.filter(action => keepAction(action.id));
            updated.disabledReason = { message: "conversation-connecting", args: { provider: "Codex" } };
        }
        if (event.kind === "textSubmitted")
        {
            updated.operation = { submissionId: event.submission_id, state: { kind: "admitted" } };
            if (event.control_id === "composer")
            {
                let textRevision = "2";
                if (event.text === "Long reply")
                {
                    textRevision = "3";
                }
                if (event.text === "Continue long reply")
                {
                    textRevision = "4";
                }
                const text = conversationText[textRevision];
                if (text === undefined)
                {
                    throw new Error("Missing conversation text fixture");
                }
                const lines = text.split("\n");
                updated.messages = updated.messages.map(message =>
                {
                    return message.role === "assistant"
                        ? {
                            ...message,
                            document: {
                                ...message.document,
                                revision: textRevision,
                                utf16Length: text.length,
                                lineCount: lines.length,
                                maxLineLength: Math.max(...lines.map(line => line.length)),
                                totalChunks: Math.ceil(text.length / DETAIL_TEXT_BATCH_CHARS)
                            }
                        }
                        : message;
                });
            }
            if (event.control_id === "rename")
            {
                updated.title = event.text;
                updated.operation.state = { kind: "completed" };
            }
            state.snapshot.navigation.conversationInput = {
                routeId: 1,
                binding: updated.binding,
                nextSubmission: event.submission_id + 1,
                consumedPermissions: []
            };
        }
        if (event.kind === "permissionSelected")
        {
            updated.permissions = [];
        }
        state.snapshot.navigation = {
            ...state.snapshot.navigation,
            revision: state.snapshot.navigation.revision + 1,
            current: {
                ...current,
                revision: (state.snapshot.navigation.current?.revision ?? current.revision) + 1,
                view: { kind: "conversation", conversation: updated }
            }
        };
        state.publish();
        return {
            viewRevision: state.snapshot.navigation.current?.revision ?? 1,
            navigationRevision: state.snapshot.navigation.revision
        };
    };

    const completeConversationRestore = (working = false): void =>
    {
        const current = state.snapshot.navigation.current;
        if (state.variant !== "conversation-loading" || current?.view.kind !== "conversation")
        {
            throw new Error("Expected the restoring conversation fixture");
        }
        state.snapshot.navigation = {
            ...state.snapshot.navigation,
            revision: state.snapshot.navigation.revision + 1,
            current: {
                ...current,
                revision: current.revision + 1,
                view: { kind: "conversation", conversation: { ...conversation, working, permissions: [] } }
            }
        };
        state.publish();
    };

    return {
        handleEvent,
        readSource,
        readText,
        controls: {
            completeConversationRestore,
            publishConversationFeedback(ready = false): void
            {
                const current = state.snapshot.navigation.current;
                if (state.variant !== "conversation-loading" || current?.view.kind !== "conversation")
                {
                    throw new Error("Expected the conversation feedback fixture");
                }
                const messages = Object.entries({ ...historyPrompts, feedback: ready ? "Reply started." : "" }).map((
                    [id, text]
                ) => ({
                    id,
                    role: id === "feedback" ? "assistant" as const : "user" as const,
                    severity: null,
                    label: null,
                    document: {
                        id,
                        revision: id === "feedback" && !ready ? "0" : "1",
                        utf16Length: text.length,
                        lineCount: 1,
                        maxLineLength: text.length,
                        totalChunks: Math.max(1, Math.ceil(text.length / DETAIL_TEXT_BATCH_CHARS))
                    }
                }));
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: {
                            kind: "conversation",
                            conversation: { ...conversation, messages, working: true, permissions: [] }
                        }
                    }
                };
                state.publish();
            },
            publishConversationStatus(status): void
            {
                completeConversationRestore();
                const current = state.snapshot.navigation.current;
                if (current?.view.kind !== "conversation")
                {
                    throw new Error("Expected a conversation status fixture");
                }
                const view = current.view.conversation;
                view.disabledReason = null;
                view.actions = view.actions.map(action => ({ ...action, enabled: true }));
                view.operation = null;
                if (status === "failed" || status === "signin" || status === "writer")
                {
                    view.messages = [...view.messages, {
                        id: "cli-error",
                        details: { timestamp: 1_700_000_000, activity: false, durationMs: null, attachments: [] },
                        explanation: status === "writer" ? { message: "conversation-thread-in-use" } : undefined,
                        role: "system",
                        severity: "error",
                        label: {
                            message: status !== "signin" ? "conversation-error" : "context-codex-sign-in-required"
                        },
                        document: {
                            id: status === "writer" ? "writer-error" : "cli-error",
                            revision: "1",
                            utf16Length: (status === "writer"
                                ? "thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer"
                                : "401 Unauthorized: CLI request failed").length,
                            lineCount: 1,
                            maxLineLength: "401 Unauthorized: CLI request failed".length,
                            totalChunks: 1
                        }
                    }];
                }
                if (status === "setup")
                {
                    view.setup = setupConversation.setup;
                    view.rename = null;
                    view.actions = setupConversation.actions;
                    view.disabledReason = null;
                    view.actions = view.actions.map(action => ({ ...action, enabled: true }));
                }
                if (status === "interrupted")
                {
                    view.messages = view.messages.map(message =>
                    {
                        return message.role === "assistant"
                            ? { ...message, role: "tool", interrupted: true, label: { message: "tool-interrupted" } }
                            : message;
                    });
                }
                state.publish();
            },
            publishContinuousTranscript(items): void
            {
                const current = state.snapshot.navigation.current;
                if (current?.view.kind !== "conversation")
                {
                    throw new Error("Expected a conversation");
                }
                current.view.conversation.messages = items.map(item =>
                {
                    const chars = Array.from(item.text);
                    const chunks: string[] = [];
                    for (let offset = 0; offset < chars.length || offset === 0; offset += DETAIL_TEXT_BATCH_CHARS)
                    {
                        chunks.push(chars.slice(offset, offset + DETAIL_TEXT_BATCH_CHARS).join(""));
                    }
                    state.continuousChunks.set(item.id, chunks);
                    historyPrompts[item.id] = item.text;
                    return {
                        id: item.id,
                        role: item.role,
                        details: item.details,
                        severity: null,
                        label: null,
                        document: {
                            id: item.id,
                            revision: "1",
                            utf16Length: item.text.length,
                            lineCount: item.text.split("\n").length,
                            maxLineLength: item.text.length,
                            totalChunks: chunks.length
                        }
                    };
                });
                current.view.conversation.loading = undefined;
                current.revision++;
                state.snapshot.navigation.revision++;
                state.publish();
            },
            publishActivityPhase(phase): void
            {
                const current = state.snapshot.navigation.current;
                if (current?.view.kind !== "conversation")
                {
                    throw new Error("Expected conversation");
                }
                const view = structuredClone(richConversation);
                const [user, tool, search, answer] = view.messages;
                if (!user || !tool || !search || !answer)
                {
                    throw new Error("Missing activity fixture");
                }
                for (const item of [user, tool, search, answer])
                {
                    item.id = `running-${item.id}`;
                    if (item.details)
                    {
                        item.details.turnId = "rich-turn";
                        if (phase !== 2)
                        {
                            delete item.details.turnDurationMs;
                        }
                    }
                }
                if (phase === 0)
                {
                    user.id = "pending-user";
                }
                if (phase === 3)
                {
                    tool.document = { ...tool.document, utf16Length: 0 };
                    if (tool.details)
                    {
                        delete tool.details.summary;
                        tool.details.turnDurationMs = 14321;
                    }
                }
                const completed = phase === 3 ? [user, tool, answer] : [user, answer, tool, search];
                view.messages = phase === 0 ? [user] : completed;
                view.working = phase < 2;
                view.actions = view.actions.filter(action => action.role !== "stop");
                if (view.working)
                {
                    view.actions.push({
                        id: "stop",
                        title: "Stop",
                        icon: "square",
                        role: "stop",
                        style: "secondary",
                        enabled: true,
                        allow_default_execution: false,
                        group: null
                    });
                }
                state.snapshot.navigation = {
                    ...state.snapshot.navigation,
                    revision: state.snapshot.navigation.revision + 1,
                    current: {
                        ...current,
                        revision: current.revision + 1,
                        view: { kind: "conversation", conversation: view }
                    }
                };
                state.publish();
            },
            publishSubmissionReply(complete, repeats = 40): void
            {
                const current = state.snapshot.navigation.current;
                if (current?.view.kind !== "conversation")
                {
                    throw new Error("Expected conversation");
                }
                const view = current.view.conversation;
                const id = "submission-answer";
                const text = `The submitted answer stays readable.\n\n${"Stable streaming content. ".repeat(repeats)}`;
                state.continuousChunks.set(id, [text]);
                if (!view.messages.some(message => message.id === id))
                {
                    view.messages.push({
                        id,
                        role: "assistant",
                        severity: null,
                        label: null,
                        document: {
                            id,
                            revision: "1",
                            utf16Length: text.length,
                            lineCount: 3,
                            maxLineLength: text.length,
                            totalChunks: 1
                        }
                    });
                }
                const answer = view.messages.find(message => message.id === id);
                if (!answer)
                {
                    throw new Error("Missing submission answer");
                }
                answer.document = {
                    ...answer.document,
                    revision: String(current.revision + 1),
                    utf16Length: text.length,
                    maxLineLength: text.length
                };
                state.submissionTexts.set(answer.document.revision, text);
                view.working = !complete;
                current.revision++;
                state.snapshot.navigation.revision++;
                state.publish();
            }
        }
    };
}
