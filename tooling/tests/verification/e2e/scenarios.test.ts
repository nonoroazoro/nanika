import { describe, expect, test } from "vitest";

import {
    assertScenarioPlatform,
    e2eUsageMessage,
    listE2eScenarios,
    parseE2eScenario,
    scenarioSpec
} from "../../../verification/e2e/scenarios.ts";

describe("e2e scenario registry", () =>
{
    test("defaults undefined argument to application and rejects unknown or prototype-key scenarios", () =>
    {
        expect(parseE2eScenario(undefined)).toBe("application");
        for (const name of listE2eScenarios())
        {
            expect(parseE2eScenario(name)).toBe(name);
        }
        for (const invalid of ["unknown-scenario", "toString", "constructor", "__proto__"])
        {
            expect(() => parseE2eScenario(invalid)).toThrow(e2eUsageMessage());
        }
        expect(e2eUsageMessage()).toContain("markdown");
        expect(e2eUsageMessage()).toContain("codex-signin");
    });

    test("enforces macosOnly prerequisite including markdown scenario", () =>
    {
        expect(() =>
        {
            assertScenarioPlatform("markdown", "darwin");
        }).not.toThrow();
        expect(() =>
        {
            assertScenarioPlatform("markdown", "win32");
        }).toThrow("macOS native behavior");
        expect(() =>
        {
            assertScenarioPlatform("codex-motion", "win32");
        }).toThrow("macOS native behavior");
        expect(() =>
        {
            assertScenarioPlatform("application", "win32");
        }).not.toThrow();
        expect(() =>
        {
            assertScenarioPlatform("codex", "win32");
        }).not.toThrow();
    });

    test("exposes authoritative codex mode, session ownership, modal cleanup, and native input targeting", () =>
    {
        expect(scenarioSpec("application").codexMode).toBeUndefined();
        expect(scenarioSpec("markdown").codexMode).toBe("markdown");
        expect(scenarioSpec("codex-onboarding").codexMode).toBe("setup");
        expect(scenarioSpec("codex").codexMode).toBe("1");

        expect(Boolean(scenarioSpec("application").ownsCodexSession)).toBe(false);
        expect(Boolean(scenarioSpec("codex-motion").ownsCodexSession)).toBe(false);
        expect(Boolean(scenarioSpec("codex").ownsCodexSession)).toBe(true);
        expect(Boolean(scenarioSpec("codex-send").ownsCodexSession)).toBe(true);
        expect(Boolean(scenarioSpec("codex-signin").ownsCodexSession)).toBe(true);

        expect(Boolean(scenarioSpec("application").modalCleanup)).toBe(false);
        expect(Boolean(scenarioSpec("markdown").modalCleanup)).toBe(false);
        expect(Boolean(scenarioSpec("codex-quit").modalCleanup)).toBe(true);
        expect(Boolean(scenarioSpec("codex-signin").modalCleanup)).toBe(true);

        expect(Boolean(scenarioSpec("application").ownedInput)).toBe(false);
        expect(Boolean(scenarioSpec("markdown").ownedInput)).toBe(true);
        expect(Boolean(scenarioSpec("codex-motion").ownedInput)).toBe(true);
    });
});
