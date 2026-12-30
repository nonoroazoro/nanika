import { Channel } from "@tauri-apps/api/core";

import { invokeCommand } from "./invokeCommand";

import type { NanikaBridge } from "./NanikaBridge";
import type { ComposerDropEvent } from "../generated/ComposerDropEvent";
import type { ConversationPromptPart } from "../generated/ConversationPromptPart";
import type { RootSearchSnapshot as SearchUpdate } from "../generated/RootSearchSnapshot";
import type { RootSearchSnapshot } from "../types/RootSearchSnapshot";

let _rangeSequence = 0;
const _composerDropListeners = new Set<(event: ComposerDropEvent) => void>();

export const tauriBridge: NanikaBridge = {
    readResources: async request => invokeCommand("read_localization_resources", { request }),
    readStartupDiagnostic: async sessionId => invokeCommand("read_startup_diagnostic", { sessionId }),
    readConfigurationMenu: async request => invokeCommand("read_configuration_menu", { request }),
    invokeConfigurationMenu: async (request, operation) =>
        invokeCommand("invoke_configuration_menu", { request, operation }),
    readSource: async request => invokeCommand("read_text", { request }),
    readText: async request =>
    {
        const result = await invokeCommand("read_text", {
            request: { ...request, read: { kind: "text", read: request.read } }
        });
        if (result.kind !== "text")
        {
            throw new Error("Unexpected source response");
        }
        return result.chunk;
    },
    readKeyboardLayout: async () => invokeCommand("read_keyboard_layout"),
    readContextMenu: async request => invokeCommand("read_context_menu", { request }),
    invokeContextMenu: async (request, actionId, confirmed, disableConfirmation) =>
        invokeCommand("invoke_context_menu", {
            request,
            actionId,
            confirmed,
            disableConfirmation: disableConfirmation ? true : null
        }),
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
                    await invokeCommand("acknowledge_search", {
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
        return invokeCommand("open_session", { updates, composerDrops });
    },
    closeSession: async sessionId => invokeCommand("close_session", { sessionId }),
    readResults: async request => invokeCommand("read_results", { request: { ...request, rangeId: ++_rangeSequence } }),
    publishQuery: async request => invokeCommand("publish_query", { request }),
    invokeCandidate: async request => invokeCommand("invoke_candidate", { request }),
    viewEvent: async request => invokeCommand("view_event", { request }),
    pickComposerFiles: async request =>
    {
        const parts = await invokeCommand("pick_composer_files", { request });
        return parts.filter(
            (part): part is Extract<ConversationPromptPart, { kind: "file"; }> => part.kind === "file"
        );
    },
    openLocalFile: async request => invokeCommand("open_local_file", { request }),
    subscribeComposerDrops: listener =>
    {
        _composerDropListeners.add(listener);
        return () =>
        {
            _composerDropListeners.delete(listener);
        };
    },
    dismissLauncher: async () => invokeCommand("dismiss_launcher"),
    openSettings: async extensionId => invokeCommand("open_settings", { extensionId: extensionId ?? null })
};
