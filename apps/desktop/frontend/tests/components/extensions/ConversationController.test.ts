import assert from "node:assert/strict";
import { beforeEach, expect, test, vi } from "vitest";

const confirmationMock = vi.hoisted(() => ({
    confirmAction: vi.fn<() => Promise<{ confirmed: boolean; skipFutureConfirmation: boolean; }>>()
        .mockResolvedValue({ confirmed: true, skipFutureConfirmation: false })
}));

vi.mock("../../../src/ui/confirmation", () => ({ confirmAction: confirmationMock.confirmAction }));

import { ConversationDraftStore } from "../../../src/bridge/ConversationDraftStore";
import { ConversationController } from "../../../src/components/extensions/ConversationController.svelte";
import { TextPresentation } from "../../../src/localization/TextPresentation";

import type { ComposerEditor } from "../../../src/components/composer/ComposerEditor";
import type { ConversationControllerHost } from "../../../src/components/extensions/ConversationController.svelte";
import type { Action } from "../../../src/generated/Action";
import type { ConversationInputSnapshot } from "../../../src/generated/ConversationInputSnapshot";
import type { ConversationMessage } from "../../../src/generated/ConversationMessage";
import type { ConversationView } from "../../../src/generated/ConversationView";
import type { SourceChunk } from "../../../src/generated/SourceChunk";
import type { SourceRead } from "../../../src/generated/SourceRead";
import type { ViewInteraction } from "../../../src/types/ViewInteraction";

beforeEach(() =>
{
    confirmationMock.confirmAction.mockClear();
    confirmationMock.confirmAction.mockResolvedValue({ confirmed: true, skipFutureConfirmation: false });
});

test("maintains O(1) indexed messages, streams chunks, and derives composer/error contracts", async () =>
{
    const view = _conversationView("binding-1", {
        composerEnabled: false,
        disabledReason: "Provider quota exhausted",
        operationError: "Turn timed out"
    });
    const draftStore = new ConversationDraftStore();
    const presentation = new TextPresentation(undefined, "macos", []);
    const onEvent = vi.fn<ConversationControllerHost["onEvent"]>().mockResolvedValue(1);
    const onSourceRead = vi.fn<ConversationControllerHost["onSourceRead"]>(async (read: SourceRead) =>
    {
        if (read.kind === "transcript" && read.read.kind === "index")
        {
            return {
                kind: "transcript",
                source: view.transcript,
                offset: 0,
                next: null,
                entries: [
                    {
                        ordinal: 0,
                        preview: "Hello",
                        message: _message("msg-1", "assistant", "doc-1")
                    }
                ]
            } satisfies SourceChunk;
        }
        return {
            kind: "text",
            chunk: {
                documentId: "doc-1",
                revision: "1",
                index: 0,
                value: "Answer body"
            }
        } satisfies SourceChunk;
    });

    const controller = new ConversationController({
        authority: () => ({
            routeId: 1,
            binding: view.binding,
            nextSubmission: 5,
            consumedPermissions: []
        }),
        composerInput: () => undefined,
        draftStore: () => draftStore,
        jumpToLatest: vi.fn<() => void>(),
        onEvent,
        onSourceRead,
        presentation: () => presentation,
        renameButton: () => undefined,
        revision: () => 2,
        root: () => undefined,
        routeId: () => 1,
        view: () => view,
        visible: () => true
    });

    controller.syncBinding();
    controller.transcript.setActive(true);
    controller.lane.setActive(true);
    controller.transcript.replace(view.transcript);

    await vi.waitFor(() =>
    {
        expect(controller.messagesById.get("msg-1")?.id).toBe("msg-1");
    });

    const loaded = controller.messagesById.get("msg-1");
    assert.ok(loaded);
    controller.syncVisibleMessages([loaded]);

    await vi.waitFor(() =>
    {
        expect(controller.displayed.get(controller.displayKey("doc-1"))?.chunk.value).toBe("Answer body");
    });

    expect(controller.composerAction?.enabled).toBe(false);
    expect(controller.disabledReasonText).toBe("Provider quota exhausted");
    expect(controller.operationErrorText).toBe("Turn timed out");
    controller.dispose();
});

test("preserves bounded 16-entry disclosure continuity per binding and prioritizes stop", async () =>
{
    let currentView = _conversationView("b-0");
    let currentAuthority: ConversationInputSnapshot = {
        routeId: 1,
        binding: "b-0",
        nextSubmission: 1,
        consumedPermissions: []
    };
    const draftStore = new ConversationDraftStore();
    const presentation = new TextPresentation(undefined, "macos", []);
    const onEvent = vi.fn<ConversationControllerHost["onEvent"]>().mockResolvedValue(2);

    const controller = new ConversationController({
        authority: () => currentAuthority,
        composerInput: () => undefined as ComposerEditor | undefined,
        draftStore: () => draftStore,
        jumpToLatest: vi.fn<() => void>(),
        onEvent,
        onSourceRead: async () => ({
            kind: "transcript",
            source: currentView.transcript,
            offset: 0,
            next: null,
            entries: []
        }),
        presentation: () => presentation,
        renameButton: () => undefined,
        revision: () => 1,
        root: () => undefined,
        routeId: () => 1,
        view: () => currentView,
        visible: () => true
    });

    // Populate 17 distinct bindings so b-0 gets evicted past the 16-entry bound while b-1..b-16 survive.
    for (let index = 0; index < 17; index++)
    {
        const binding = `b-${index}`;
        currentView = _conversationView(binding);
        currentAuthority = { routeId: 1, binding, nextSubmission: 1, consumedPermissions: [] };
        controller.syncBinding();
        controller.setDisclosure(`turn-${index}`, false, false, index % 2 === 0);
        controller.renaming = true;
        controller.completionIndex = 2;
        controller.contextOpen = true;
    }

    // Returning to b-1 preserves its saved disclosure while transient flags reset.
    currentView = _conversationView("b-1");
    currentAuthority = { routeId: 1, binding: "b-1", nextSubmission: 3, consumedPermissions: [] };
    controller.syncBinding();
    expect(controller.disclosures.get("turn-1")).toEqual({ attention: false, open: false, working: false });
    expect(controller.renaming).toBe(false);
    expect(controller.completionIndex).toBe(0);
    expect(controller.contextOpen).toBe(false);

    // Returning to b-0 reflects LRU eviction (no retained disclosure).
    currentView = _conversationView("b-0");
    currentAuthority = { routeId: 1, binding: "b-0", nextSubmission: 4, consumedPermissions: [] };
    controller.syncBinding();
    expect(controller.disclosures.has("turn-0")).toBe(false);

    // Priority stop dispatches immediately without waiting on confirmation when unconfirmed.
    const pendingStop = Promise.withResolvers<number | null>();
    onEvent.mockImplementationOnce(async () => pendingStop.promise);
    const stopPromise = controller.stop();
    expect(controller.stopping).toBe(true);
    expect(onEvent).toHaveBeenCalledWith<[ViewInteraction, { priority?: boolean; } | undefined]>(
        {
            kind: "conversation",
            event: {
                kind: "actionInvoked",
                binding: "b-0",
                submission_id: 4,
                action_id: "stop",
                invocation: "explicit"
            }
        },
        { priority: true }
    );
    expect(confirmationMock.confirmAction).not.toHaveBeenCalled();
    pendingStop.resolve(5);
    await stopPromise;
    expect(controller.pendingStop).toBe(4);
    controller.dispose();
});

test("syncBinding immediately switches draft controls and resets stale composer parts", () =>
{
    let activeBinding = "binding-a";
    let activeView = _conversationView(activeBinding);
    const draftStore = new ConversationDraftStore();
    const presentation = new TextPresentation(undefined, "macos", []);
    const onEvent = vi.fn<ConversationControllerHost["onEvent"]>().mockResolvedValue(1);
    const onSourceRead = vi.fn<ConversationControllerHost["onSourceRead"]>().mockResolvedValue({
        kind: "transcript",
        source: activeView.transcript,
        offset: 0,
        next: null,
        entries: []
    });

    const controller = new ConversationController({
        view: () => activeView,
        routeId: () => 1,
        revision: () => 1,
        authority: () => undefined,
        draftStore: () => draftStore,
        presentation: () => presentation,
        visible: () => true,
        root: () => undefined,
        renameButton: () => undefined,
        composerInput: () => undefined,
        jumpToLatest: () =>
        {},
        onEvent,
        onSourceRead
    });

    controller.syncBinding();
    controller.editComposerParts([{ kind: "text", text: "Draft from binding A" }]);
    controller.composerParts = controller.controllerFor(activeView.composer.id).parts;
    expect(controller.composerParts).toEqual([{ kind: "text", text: "Draft from binding A" }]);

    activeBinding = "binding-b";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();

    expect(controller.composerParts).toEqual([]);
    expect(controller.controllerFor(activeView.composer.id).text).toBe("");
    controller.dispose();
});

test("preserves restored disclosures on transcript hydration and isolates stale submit or stop settlements", async () =>
{
    let activeBinding = "binding-a";
    let activeRouteId = 1;
    let activeView = _conversationView(activeBinding);
    const pendingSend = Promise.withResolvers<number | null>();
    const pendingStop = Promise.withResolvers<number | null>();
    const draftStore = new ConversationDraftStore();
    const presentation = new TextPresentation(undefined, "macos", []);
    const jumpToLatest = vi.fn<() => void>();
    const onEvent = vi.fn<ConversationControllerHost["onEvent"]>(async event =>
    {
        if (event.kind === "conversation" && event.event.kind === "promptSubmitted")
        {
            return pendingSend.promise;
        }
        return pendingStop.promise;
    });
    const onSourceRead = vi.fn<ConversationControllerHost["onSourceRead"]>(async () =>
    {
        return {
            kind: "transcript",
            source: activeView.transcript,
            offset: 0,
            next: null,
            entries: [
                {
                    ordinal: 0,
                    preview: "Question",
                    message: _message("turn-1", "user", "doc-1")
                }
            ]
        } satisfies SourceChunk;
    });

    const controller = new ConversationController({
        view: () => activeView,
        routeId: () => activeRouteId,
        revision: () => 1,
        authority: () => ({
            routeId: activeRouteId,
            binding: activeBinding,
            nextSubmission: 9,
            consumedPermissions: []
        }),
        draftStore: () => draftStore,
        presentation: () => presentation,
        visible: () => true,
        root: () => undefined,
        renameButton: () => undefined,
        composerInput: () => undefined,
        jumpToLatest,
        onEvent,
        onSourceRead
    });

    controller.syncBinding();
    controller.setDisclosure("turn-1", false, true, true);
    controller.editComposerParts([{ kind: "text", text: "Prompt on A" }]);

    // Switch away to binding B, then switch back to A and hydrate transcript: disclosures must survive reset.
    activeBinding = "binding-b";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();
    expect(controller.disclosures.size).toBe(0);

    activeBinding = "binding-a";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();
    controller.transcript.replace(activeView.transcript);
    await vi.waitFor(() =>
    {
        expect(controller.timeline.messages).toHaveLength(1);
    });
    expect(controller.disclosures.get("turn-1")).toEqual({ working: false, attention: true, open: true });

    // Start submit and stop on binding A, then switch to route 2 before either resolves.
    const submitRun = controller.submit(activeView.composer.id);
    const stopRun = controller.stop();
    expect(controller.stopping).toBe(true);

    activeRouteId = 2;
    activeBinding = "binding-c";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();
    expect(controller.stopping).toBe(false);

    pendingSend.resolve(10);
    pendingStop.resolve(11);
    await Promise.all([submitRun, stopRun]);

    expect(jumpToLatest).not.toHaveBeenCalled();
    expect(controller.stopping).toBe(false);
    expect(controller.pendingStop).toBeNull();
    controller.dispose();
});

test("preserves consumed submission sequence per binding across A -> B -> A switches", async () =>
{
    let activeBinding = "binding-a";
    let activeView = _conversationView(activeBinding);
    const draftStore = new ConversationDraftStore();
    const presentation = new TextPresentation(undefined, "macos", []);
    const onEvent = vi.fn<ConversationControllerHost["onEvent"]>().mockResolvedValue(1);
    const onSourceRead = vi.fn<ConversationControllerHost["onSourceRead"]>().mockResolvedValue({
        kind: "transcript",
        source: activeView.transcript,
        offset: 0,
        next: null,
        entries: []
    });

    const controller = new ConversationController({
        view: () => activeView,
        routeId: () => 1,
        revision: () => 1,
        authority: () => ({
            routeId: 1,
            binding: activeBinding,
            nextSubmission: 9,
            consumedPermissions: []
        }),
        draftStore: () => draftStore,
        presentation: () => presentation,
        visible: () => true,
        root: () => undefined,
        renameButton: () => undefined,
        composerInput: () => undefined,
        jumpToLatest: () =>
        {},
        onEvent,
        onSourceRead
    });

    controller.syncBinding();
    expect(controller.authority()?.nextSubmission).toBe(9);
    controller.editComposerParts([{ kind: "text", text: "First A" }]);
    await controller.submit(activeView.composer.id);
    expect(controller.authority()?.nextSubmission).toBe(10);

    // Switching to B uses B's authority without borrowing A's consumed floor, and returning to A keeps 10.
    activeBinding = "binding-b";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();
    expect(controller.authority()?.nextSubmission).toBe(9);

    activeBinding = "binding-a";
    activeView = _conversationView(activeBinding);
    controller.syncBinding();
    expect(controller.authority()?.nextSubmission).toBe(10);
    controller.dispose();
});

function _message(id: string, role: ConversationMessage["role"], docId: string): ConversationMessage
{
    return {
        id,
        role,
        severity: null,
        label: null,
        document: {
            id: docId,
            revision: "1",
            utf16Length: 11,
            lineCount: 1,
            maxLineLength: 11,
            totalChunks: 1
        }
    };
}

function _conversationView(
    binding: string,
    options: { composerEnabled?: boolean; disabledReason?: string; operationError?: string; } = {}
): ConversationView
{
    const actions: Action[] = [
        {
            id: "send",
            title: "Send",
            style: "primary",
            enabled: options.composerEnabled ?? true,
            allow_default_execution: false,
            group: null
        },
        {
            id: "stop",
            title: "Stop",
            role: "stop",
            style: "secondary",
            enabled: true,
            allow_default_execution: false,
            group: null
        }
    ];
    return {
        binding,
        title: "Conversation",
        metadata: [],
        working: true,
        transcript: { id: `tr-${binding}`, revision: 1, count: 1 },
        selects: [],
        composer: {
            id: "composer",
            actionId: "send",
            placeholder: "Message",
            maxChars: 2048
        },
        rename: null,
        actions,
        disabledReason: options.disabledReason ?? null,
        operation: options.operationError
            ? {
                submissionId: 1,
                state: { kind: "failed", message: options.operationError }
            }
            : null,
        permissions: []
    };
}
