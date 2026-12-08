import type { BrowserCommand } from "./BrowserCommand.ts";

/**
 * Navigate to a verification surface query or URL and optionally wait for its readiness selector.
 * @param browser Headless browser command runner
 * @param target Query string (`?surface=...`) or full HTTP URL
 * @param readySelector Optional selector awaited after navigation
 */
export async function openSurface(
    browser: BrowserCommand,
    target: string,
    readySelector?: string
): Promise<void>
{
    if (target.startsWith("?"))
    {
        await browser("eval", `location.search = ${JSON.stringify(target)}; true`);
    }
    else
    {
        await browser("open", target);
    }
    if (readySelector)
    {
        await browser("wait", readySelector);
    }
}

/**
 * Assert that the active browser page initialized `window.verificationErrors` and recorded zero errors.
 * @param browser Headless browser command runner
 * @param separator Separator used to join multiple error strings
 */
export async function verifyNoVerificationErrors(
    browser: BrowserCommand,
    separator = "\n"
): Promise<void>
{
    await browser(
        "eval",
        `(() => { if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors'); if (window.verificationErrors.length) throw new Error(window.verificationErrors.join(${
            JSON.stringify(separator)
        })); return true; })()`
    );
}
