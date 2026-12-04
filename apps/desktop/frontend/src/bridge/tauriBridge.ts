import { Channel, invoke } from "@tauri-apps/api/core";

import type { NanikaBridge } from "./index";
import type { ComposerDropEvent } from "../generated/ComposerDropEvent";
import type { RootSearchSnapshot as SearchUpdate } from "../generated/RootSearchSnapshot";
import type { SourceChunk } from "../generated/SourceChunk";
import type { RootSearchSnapshot } from "../types/RootSearchSnapshot";

let _rangeSequence = 0;
const _composerDropListeners = new Set<(event: ComposerDropEvent) => void>();

export const tauriBridge: NanikaBridge = {
    readResources: async request => invoke("read_localization_resources", { request }),
    readStartupDiagnostic: async sessionId => invoke("read_startup_diagnostic", { sessionId }),
    readConfigurationMenu: async request => invoke("read_configuration_menu", { request }),
    invokeConfigurationMenu: async (request, operation) => invoke("invoke_configuration_menu", { request, operation }),
    readSource: async request => invoke("read_text", { request }),
    readText: async request =>
    {
        const result = await invoke<SourceChunk>("read_text", {
            request: { ...request, read: { kind: "text", read: request.read } }
        });
        if (result.kind !== "text")
        {
            throw new Error("Unexpected source response");
        }
        return result.chunk;
    },
    readKeyboardLayout: async () => invoke("read_keyboard_layout"),
    readContextMenu: async request => invoke("read_context_menu", { request }),
    invokeContextMenu: async (request, actionId, confirmed) =>
        invoke("invoke_context_menu", { request, actionId, confirmed }),
    openSession: async (listener, onError) =>
    {
        _rangeSequence = 0;
        let previous: RootSearchSnapshot | null = null;
        const updates = new Channel<SearchUpdate>(update =>
        {
            try
            {
                const localization = update.localization ?? previous?.localization;
                if (
                    !localization
                    || (!previous && (update.results === undefined || update.navigation.current === undefined))
                )
                {
                    throw new Error("The first session update must include results, navigation, and localization.");
                }
                const snapshot: RootSearchSnapshot = {
                    ...update,
                    localization,
                    results: update.results ?? previous?.results ?? [],
                    navigation: {
                        ...update.navigation,
                        current: update.navigation.current === undefined
                            ? previous?.navigation.current ?? null
                            : update.navigation.current
                    }
                };
                previous = snapshot;
                void Promise.resolve(listener(snapshot)).then(async () =>
                {
                    await invoke("acknowledge_search", {
                        sessionId: snapshot.sessionId,
                        revision: snapshot.revision
                    });
                }).catch(onError);
            }
            catch (error)
            {
                onError(error);
            }
        });
        const composerDrops = new Channel<ComposerDropEvent>(event =>
        {
            for (const dropListener of _composerDropListeners)
            {
                dropListener(event);
            }
        });
        return invoke("open_session", { updates, composerDrops });
    },
    closeSession: async sessionId => invoke("close_session", { sessionId }),
    readResults: async request => invoke("read_results", { request: { ...request, rangeId: ++_rangeSequence } }),
    publishQuery: async request => invoke("publish_query", { request }),
    invokeCandidate: async request => invoke("invoke_candidate", { request }),
    viewEvent: async request => invoke("view_event", { request }),
    pickComposerFiles: async request => invoke("pick_composer_files", { request }),
    subscribeComposerDrops: listener =>
    {
        _composerDropListeners.add(listener);
        return () =>
        {
            _composerDropListeners.delete(listener);
        };
    },
    dismissLauncher: async () => invoke("dismiss_launcher"),
    openSettings: async extensionId => invoke("open_settings", { extensionId: extensionId ?? null })
};
