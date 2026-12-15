import { verifyConversationLayoutShift } from "./conversation.ts";
import { verifyLauncherLayoutShift } from "./launcher.ts";
import { verifySettingsLayoutShift } from "./settings.ts";
import { verifyNoVerificationErrors } from "../../browser-assertions.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Exercises dedicated post-paint layout-shift and scroll-stability assertions across
 * Conversation, Launcher/Extensions, and Settings.
 * @param browser Owned headless Chromium session
 */
export async function verifyLayoutShift(browser: BrowserCommand): Promise<void>
{
    await verifyConversationLayoutShift(browser);
    await verifyLauncherLayoutShift(browser);
    await verifySettingsLayoutShift(browser);
    await verifyNoVerificationErrors(browser, "\n");
}
