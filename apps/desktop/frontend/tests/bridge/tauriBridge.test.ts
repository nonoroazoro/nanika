import assert from "node:assert/strict";
import { beforeEach, expect, expectTypeOf, test, vi } from "vitest";

import { TestSearchChannel } from "./TestSearchChannel";
import { tauriBridge } from "../../src/bridge/tauriBridge";
import { conversationView } from "../fixtures/conversation";

import type { NanikaBridge } from "../../src/bridge/NanikaBridge";
import type { RootSearchSnapshot as SearchUpdate } from "../../src/generated/RootSearchSnapshot";
import type { RootSearchSnapshot } from "../../src/types/RootSearchSnapshot";
import type { ViewInteraction } from "../../src/types/ViewInteraction";

const harness = vi.hoisted(() => ({
    invoke: vi.fn().mockResolvedValue(undefined)
}));

vi.mock("@tauri-apps/api/core", async () =>
{
    const { TestSearchChannel: Channel } = await import("./TestSearchChannel");
    return { invoke: harness.invoke, Channel };
});

beforeEach(() =>
{
    TestSearchChannel.instances.length = 0;
    harness.invoke.mockClear();
});

test("conversation authority updates independently of retained view and clears on exit", async () =>
{
    const snapshots: RootSearchSnapshot[] = [];
    await tauriBridge.openSession(snapshot =>
    {
        snapshots.push(snapshot);
    }, vi.fn<(error: unknown) => void>());
    const channel = TestSearchChannel.instances[0];
    assert.ok(channel);
    const initial = _update();
    initial.navigation.routeIds = [1];
    initial.navigation.current = {
        extensionName: "Fixture",
        extensionIconUrl: "icon.png",
        routeId: 1,
        extensionId: "fixture.extension",
        instanceId: 1,
        generation: 1,
        viewId: "conversation",
        revision: 1,
        view: { kind: "conversation", conversation: structuredClone(conversationView) }
    };
    initial.navigation.conversationInput = {
        routeId: 1,
        binding: "session-binding",
        nextSubmission: 1,
        consumedPermissions: []
    };
    channel.onmessage(initial);
    const next = _update();
    next.navigation.routeIds = [1];
    next.revision = 2;
    next.navigation.revision = 2;
    delete next.navigation.current;
    next.navigation.conversationInput = {
        routeId: 1,
        binding: "session-binding",
        nextSubmission: 2,
        consumedPermissions: ["permission-1"]
    };
    channel.onmessage(next);
    expect(snapshots[1]?.navigation.current).toBe(snapshots[0]?.navigation.current);
    expect(snapshots[1]?.navigation.conversationInput?.nextSubmission).toBe(2);
    expect(snapshots[1]?.navigation.conversationInput?.consumedPermissions).toEqual(["permission-1"]);
    channel.onmessage({ ..._update(), revision: 3 });
    expect(snapshots[2]?.navigation.conversationInput).toBeUndefined();
});

test("launcher resources carry instance and session authority without paths", async () =>
{
    const request = {
        surface: "launcher" as const,
        sessionId: 7,
        instanceId: 8,
        scope: { extensionId: "com.example.extension", identity: "a".repeat(64) }
    };
    await tauriBridge.readResources(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_localization_resources", { request });
    expectTypeOf<{ scope: typeof request.scope; sessionId: number; surface: "settings"; }>()
        .not.toExtend<Parameters<NanikaBridge["readResources"]>[0]>();
});

test("startup diagnostic reads carry the current session and no file path", async () =>
{
    await tauriBridge.readStartupDiagnostic(7);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_startup_diagnostic", { sessionId: 7 });
});

test("the frontend cannot send host-owned invalidation events", () =>
{
    expectTypeOf<{ kind: "invalidated"; }>().not.toExtend<ViewInteraction>();
    expectTypeOf<{ kind: "resumed"; }>().toExtend<ViewInteraction>();
    expectTypeOf<{
        operation: { event: { kind: "invalidated"; }; kind: "event"; };
        revision: number;
        routeId: number;
        sessionId: number;
    }>().not.toExtend<Parameters<NanikaBridge["viewEvent"]>[0]>();
});

test("wire omissions retain results and navigation identity; null explicitly returns to root", async () =>
{
    const snapshots: RootSearchSnapshot[] = [];
    const onError = vi.fn<(error: unknown) => void>();
    await tauriBridge.openSession(snapshot =>
    {
        snapshots.push(snapshot);
    }, onError);
    const channel = TestSearchChannel.instances[0];
    assert.ok(channel);
    const initial = _update();
    initial.navigation.current = {
        extensionName: "Test",
        extensionIconUrl: "icon.png",
        routeId: 1,
        extensionId: "test.extension",
        instanceId: 1,
        generation: 1,
        viewId: "detail",
        revision: 1,
        view: {
            kind: "detail",
            detail: {
                title: null,
                actions: [],
                metadata: [],
                content: {
                    kind: "text",
                    document: {
                        id: "text",
                        revision: "v1",
                        utf16Length: 4,
                        lineCount: 1,
                        maxLineLength: 4,
                        totalChunks: 1
                    },
                    syntax_highlighting: true,
                    value: "Text"
                }
            }
        }
    };
    channel.onmessage(initial);
    const delta = _update();
    delta.revision = 2;
    delete delta.results;
    delete delta.localization;
    delete delta.navigation.current;
    channel.onmessage(delta);
    expect(snapshots[1]?.localization).toBe(snapshots[0]?.localization);
    expect(snapshots[1]?.results).toBe(snapshots[0]?.results);
    expect(snapshots[1]?.navigation.current).toBe(snapshots[0]?.navigation.current);
    channel.onmessage({ ...delta, revision: 3, navigation: { ...delta.navigation, current: null } });
    expect(snapshots[2]?.navigation.current).toBeNull();
    await Promise.resolve();
    expect(harness.invoke).toHaveBeenLastCalledWith("acknowledge_search", { sessionId: 1, revision: 3 });
    expect(onError).not.toHaveBeenCalled();
});

test("resource preparation settles before the host can send another search delivery", async () =>
{
    const preparation = Promise.withResolvers<undefined>();
    const onError = vi.fn<(error: unknown) => void>();
    await tauriBridge.openSession(async () =>
    {
        await preparation.promise;
    }, onError);
    const channel = TestSearchChannel.instances[0];
    assert.ok(channel);
    channel.onmessage(_update());
    await Promise.resolve();
    expect(harness.invoke).not.toHaveBeenCalledWith("acknowledge_search", expect.anything());
    preparation.resolve(undefined);
    await vi.waitFor(() =>
    {
        expect(harness.invoke).toHaveBeenLastCalledWith("acknowledge_search", { sessionId: 1, revision: 1 });
    });
    expect(onError).not.toHaveBeenCalled();
});

test("a partial first delivery is rejected without acknowledgement", async () =>
{
    const listener = vi.fn<(snapshot: RootSearchSnapshot) => void>();
    const onError = vi.fn<(error: unknown) => void>();
    await tauriBridge.openSession(listener, onError);
    const partial = _update();
    delete partial.results;
    const channel = TestSearchChannel.instances[0];
    assert.ok(channel);
    channel.onmessage(partial);
    expect(listener).not.toHaveBeenCalled();
    expect(onError).toHaveBeenCalledOnce();
    expect(harness.invoke).not.toHaveBeenCalledWith("acknowledge_search", expect.anything());
});

test("the bridge supplies range IDs and resets their sequence when opening a session", async () =>
{
    const request = { sessionId: 1, requestId: 1, resultRevision: 1, offset: 0, count: 10 };
    await tauriBridge.openSession(vi.fn<(snapshot: RootSearchSnapshot) => void>(), vi.fn<(error: unknown) => void>());
    await tauriBridge.readResults(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_results", { request: { ...request, rangeId: 1 } });
    await tauriBridge.readResults(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_results", { request: { ...request, rangeId: 2 } });
    await tauriBridge.openSession(vi.fn<(snapshot: RootSearchSnapshot) => void>(), vi.fn<(error: unknown) => void>());
    await tauriBridge.readResults(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_results", { request: { ...request, rangeId: 1 } });
});

function _update(): SearchUpdate
{
    return {
        navigation: { revision: 1, routeIds: [], current: null, error: null },
        sessionId: 1,
        localization: { preference: "system", locale: "en", revision: 1 },
        requestId: 1,
        revision: 1,
        query: "",
        results: [],
        resultRevision: 1,
        resultOffset: 0,
        totalResults: 0,
        phase: "ready",
        error: null,
        warnings: [],
        textInvalidations: [],
        pendingExtensions: []
    };
}

test("configuration menu bridge preserves route authority and typed operation", async () =>
{
    const request = { sessionId: 7, routeId: 11, instanceId: 3 };
    await tauriBridge.readConfigurationMenu(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("read_configuration_menu", { request });
    const operation = { kind: "set" as const, key: "example.colors", value: false, revision: 5 };
    await tauriBridge.invokeConfigurationMenu(request, operation);
    expect(harness.invoke).toHaveBeenLastCalledWith("invoke_configuration_menu", { request, operation });
});

test("composer file picker carries route and binding authority and drops flow through the session channel", async () =>
{
    const received: unknown[] = [];
    const unsubscribe = tauriBridge.subscribeComposerDrops(event =>
    {
        received.push(event);
    });
    await tauriBridge.openSession(vi.fn<(snapshot: RootSearchSnapshot) => void>(), vi.fn<(error: unknown) => void>());
    const dropChannel = TestSearchChannel.instances[1];
    assert.ok(dropChannel);
    const drop = {
        kind: "files",
        routeId: 3,
        binding: "session-binding",
        x: 40,
        y: 20,
        files: []
    };
    dropChannel.onmessage(drop);
    expect(received).toEqual([drop]);
    unsubscribe();
    dropChannel.onmessage(drop);
    expect(received).toHaveLength(1);
    const request = { sessionId: 7, routeId: 3, binding: "session-binding" };
    harness.invoke.mockResolvedValueOnce([]);
    await tauriBridge.pickComposerFiles(request);
    expect(harness.invoke).toHaveBeenLastCalledWith("pick_composer_files", { request });
});
