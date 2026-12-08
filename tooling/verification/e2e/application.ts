import { fileURLToPath } from "node:url";

import { createE2eSession } from "./E2eSession.ts";
import { assertScenarioPlatform, parseE2eScenario } from "./scenarios.ts";
import { runApplicationScenario, runImeScenario, runShortcutsScenario } from "./scenarios/application-core.ts";
import { runCodexOnboardingScenario, runCodexScenario, runCodexSendScenario } from "./scenarios/codex-core.ts";
import {
    runCodexEditingScenario,
    runCodexFocusScenario,
    runCodexHiddenMotionScenario,
    runCodexMotionScenario,
    runCodexQuitScenario,
    runCodexReconnectScenario,
    runCodexSignInScenario
} from "./scenarios/codex-lifecycle.ts";
import { runMarkdownScenario } from "./scenarios/markdown.ts";

import type { E2eDriver, E2eSession } from "./E2eSession.ts";
import type { E2eScenario } from "./scenarios.ts";

const SCENARIO_RUNNERS: Record<E2eScenario, ((session: E2eSession, driver: E2eDriver) => Promise<void>) | null> = {
    activation: null,
    application: runApplicationScenario,
    codex: runCodexScenario,
    "codex-editing": runCodexEditingScenario,
    "codex-focus": runCodexFocusScenario,
    "codex-hidden-motion": runCodexHiddenMotionScenario,
    "codex-motion": runCodexMotionScenario,
    "codex-onboarding": runCodexOnboardingScenario,
    "codex-quit": runCodexQuitScenario,
    "codex-reconnect": runCodexReconnectScenario,
    "codex-replace": runCodexReconnectScenario,
    "codex-send": runCodexSendScenario,
    "codex-signin": runCodexSignInScenario,
    ime: runImeScenario,
    markdown: runMarkdownScenario,
    shortcuts: runShortcutsScenario
};

const scenario = parseE2eScenario(process.argv[2]);
assertScenarioPlatform(scenario);

const root = fileURLToPath(new URL("../../../", import.meta.url));
const session = await createE2eSession(scenario, root);

try
{
    const driver = await session.start();
    const runner = Object.hasOwn(SCENARIO_RUNNERS, scenario) ? SCENARIO_RUNNERS[scenario] : null;
    if (runner)
    {
        await runner(session, driver);
    }
}
catch (error)
{
    await session.handleFailure(error);
}
finally
{
    await session.cleanupAndReport();
}
