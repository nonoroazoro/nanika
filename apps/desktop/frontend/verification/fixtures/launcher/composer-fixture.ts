import type { LauncherFixtureState } from "./LauncherFixtureState";
import type { ComposerDropEvent } from "../../../src/generated/ComposerDropEvent";
import type { ConversationPromptPart } from "../../../src/generated/ConversationPromptPart";

type FixtureFilePart = Extract<ConversationPromptPart, { kind: "file"; }>;

/**
 * Build composer attachment picker and file-drop fixture handlers plus global test hooks.
 * @param state Shared launcher fixture session state
 */
export function createComposerFixture(state: LauncherFixtureState): {
    installWindowHooks(): void;
    pickComposerFiles(): Promise<FixtureFilePart[]>;
    subscribeComposerDrops(dropListener: (event: ComposerDropEvent) => void): () => void;
}
{
    const composerDropListeners = new Set<(event: ComposerDropEvent) => void>();
    let pendingComposerPick: ((files: FixtureFilePart[]) => void) | undefined;
    let rejectComposerPick: ((reason: Error) => void) | undefined;
    let deferComposerPick = false;

    return {
        pickComposerFiles: async () =>
        {
            if (deferComposerPick)
            {
                deferComposerPick = false;
                return new Promise((resolve, reject) =>
                {
                    pendingComposerPick = resolve;
                    rejectComposerPick = reject;
                });
            }
            return _fixtureComposerFiles(["/tmp/screenshot.png", "/tmp/notes.txt"]);
        },
        subscribeComposerDrops: dropListener =>
        {
            composerDropListeners.add(dropListener);
            return () =>
            {
                composerDropListeners.delete(dropListener);
            };
        },
        installWindowHooks: () =>
        {
            Object.assign(window, {
                deferComposerPicker: () =>
                {
                    deferComposerPick = true;
                },
                failComposerPicker: () =>
                {
                    if (!rejectComposerPick)
                    {
                        throw new Error("No deferred picker is pending");
                    }
                    rejectComposerPick(new Error("File no longer exists"));
                    rejectComposerPick = undefined;
                    pendingComposerPick = undefined;
                },
                finishComposerPicker: async () =>
                {
                    if (!pendingComposerPick)
                    {
                        throw new Error("No deferred picker is pending");
                    }
                    pendingComposerPick(_fixtureComposerFiles(["/tmp/late.png"]));
                    pendingComposerPick = undefined;
                    rejectComposerPick = undefined;
                },
                dropComposerFiles: (paths: string[], x: number, y: number) =>
                {
                    const current = state.snapshot.navigation.current;
                    if (current?.view.kind !== "conversation")
                    {
                        return;
                    }
                    const event: ComposerDropEvent = {
                        kind: "files",
                        routeId: current.routeId,
                        binding: current.view.conversation.binding,
                        x,
                        y,
                        files: _fixtureComposerFiles(paths)
                    };
                    for (const dropListener of composerDropListeners)
                    {
                        dropListener(event);
                    }
                }
            });
        }
    };
}

function _fixtureComposerFiles(paths: string[]): FixtureFilePart[]
{
    return paths.map((path, index) => ({
        kind: "file",
        id: String(index),
        name: path.split("/").at(-1) ?? path,
        path,
        size: 128,
        image: path.endsWith(".png")
    }));
}
