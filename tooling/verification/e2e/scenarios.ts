/**
 * Metadata describing one E2E verification scenario's platform constraints, Codex ownership, and cleanup rules.
 */
interface E2eScenarioSpec
{
    readonly codexMode?: string;
    readonly macosOnly?: boolean;
    readonly modalCleanup?: boolean;
    readonly ownedInput?: boolean;
    readonly ownsCodexSession?: boolean;
}

const E2E_SCENARIOS = {
    application: {},
    markdown: { codexMode: "markdown", macosOnly: true, ownedInput: true },
    activation: {},
    ime: {},
    shortcuts: {},
    codex: { codexMode: "1", ownsCodexSession: true },
    "codex-send": { codexMode: "1", ownsCodexSession: true },
    "codex-onboarding": { codexMode: "setup" },
    "codex-quit": { codexMode: "1", macosOnly: true, ownsCodexSession: true, modalCleanup: true, ownedInput: true },
    "codex-editing": { codexMode: "1", macosOnly: true, ownsCodexSession: true, modalCleanup: true, ownedInput: true },
    "codex-motion": { codexMode: "1", macosOnly: true, modalCleanup: true, ownedInput: true },
    "codex-hidden-motion": { codexMode: "1", macosOnly: true, modalCleanup: true, ownedInput: true },
    "codex-focus": { codexMode: "1", macosOnly: true, modalCleanup: true, ownedInput: true },
    "codex-reconnect": {
        codexMode: "1",
        macosOnly: true,
        ownsCodexSession: true,
        modalCleanup: true,
        ownedInput: true
    },
    "codex-replace": { codexMode: "1", macosOnly: true, ownsCodexSession: true, modalCleanup: true, ownedInput: true },
    "codex-signin": { codexMode: "1", macosOnly: true, ownsCodexSession: true, modalCleanup: true, ownedInput: true }
} as const satisfies Record<string, E2eScenarioSpec>;

/**
 * Valid desktop E2E scenario name.
 */
export type E2eScenario = keyof typeof E2E_SCENARIOS;

/**
 * Return every supported desktop E2E scenario name.
 */
export function listE2eScenarios(): E2eScenario[]
{
    return Object.keys(E2E_SCENARIOS) as E2eScenario[];
}

/**
 * Format the CLI usage string listing every supported scenario.
 */
export function e2eUsageMessage(): string
{
    return `Usage: just verify-e2e <${listE2eScenarios().join("|")}>`;
}

/**
 * Validate a scenario argument or default to `"application"`.
 * @param candidate Raw CLI argument
 */
export function parseE2eScenario(candidate: string | undefined): E2eScenario
{
    const scenario = candidate ?? "application";
    if (!Object.hasOwn(E2E_SCENARIOS, scenario))
    {
        throw new Error(e2eUsageMessage());
    }
    return scenario as E2eScenario;
}

/**
 * Enforce platform prerequisites declared for a scenario.
 * @param scenario Target E2E scenario
 * @param platform Active OS platform identifier
 */
export function assertScenarioPlatform(scenario: E2eScenario, platform: NodeJS.Platform = process.platform): void
{
    const spec = scenarioSpec(scenario);
    if (spec.macosOnly && platform !== "darwin")
    {
        throw new Error("This scenario currently verifies macOS native behavior; Windows acceptance remains open");
    }
}

/**
 * Return metadata declared for a validated desktop E2E scenario.
 * @param scenario Target E2E scenario
 */
export function scenarioSpec(scenario: E2eScenario): E2eScenarioSpec
{
    return E2E_SCENARIOS[scenario];
}
