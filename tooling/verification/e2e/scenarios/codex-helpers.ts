import type { E2eDriver, E2eSession } from "../E2eSession.ts";

/**
 * Activate the Launcher, enter Chat, select the Codex provider, and wait for the composer
 * and status bar controls to settle.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function openCodex(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
    await (await driver.$("input[aria-label='Search for apps and commands']")).setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
        timeout: 15000
    });
    await session.key("enter", async () =>
    {
        await (await driver.$("input[aria-label='Search agents']")).waitForExist({ timeout: 30000 });
    });
    await driver.waitUntil(
        async () => (await (await driver.$("[role=option][aria-selected=true]")).getText()).includes("Codex"),
        { timeout: 30000 }
    );
    await session.key("enter", async () =>
    {
        await (await driver.$("[data-composer]")).waitForEnabled({ timeout: 30000 });
    });
    await driver.waitUntil(
        async () => !(await (await driver.$(".conversation > header .scan-progress")).isExisting()),
        {
            timeout: 30000,
            timeoutMsg: "Connected draft still displays the connection loading indicator"
        }
    );
    await (await driver.$('.conversation-status-bar [role="combobox"]')).waitForEnabled({ timeout: 30000 });
}
