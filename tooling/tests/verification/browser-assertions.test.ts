import { describe, expect, test } from "vitest";

import { openSurface, verifyNoVerificationErrors } from "../../verification/browser-assertions.ts";

import type { BrowserCommand } from "../../verification/BrowserCommand.ts";

function _createSpyBrowser(): { browser: BrowserCommand; calls: string[][]; }
{
    const calls: string[][] = [];
    const browser: BrowserCommand = async (...args) =>
    {
        await Promise.resolve();
        calls.push([...args]);
    };
    return { browser, calls };
}

describe("browser-assertions", () =>
{
    test("openSurface switches query strings via eval or navigates full URLs", async () =>
    {
        const { browser, calls } = _createSpyBrowser();
        await openSurface(browser, "?surface=launcher", ".results [role=option]");
        await openSurface(browser, "http://127.0.0.1:4173/?surface=settings");

        expect(calls).toEqual([
            ["eval", 'location.search = "?surface=launcher"; true'],
            ["wait", ".results [role=option]"],
            ["open", "http://127.0.0.1:4173/?surface=settings"]
        ]);
    });

    test("verifyNoVerificationErrors checks Array.isArray(window.verificationErrors) and joins non-empty errors", async () =>
    {
        const { browser, calls } = _createSpyBrowser();
        await verifyNoVerificationErrors(browser);
        await verifyNoVerificationErrors(browser, " | ");

        expect(calls).toEqual([
            [
                "eval",
                "(() => { if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors'); if (window.verificationErrors.length) throw new Error(window.verificationErrors.join(\"\\n\")); return true; })()"
            ],
            [
                "eval",
                "(() => { if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors'); if (window.verificationErrors.length) throw new Error(window.verificationErrors.join(\" | \")); return true; })()"
            ]
        ]);
    });
});
